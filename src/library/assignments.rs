//! Assignment requests share the journal and the request timestamp.
use super::Session;
use crate::{
    Target,
    deploy::{self, Action, Choices, Options, batch, recovery},
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::{collections::BTreeSet, path::Path};

fn words(action: Action) -> (&'static str, &'static str) {
    match action {
        Action::Enable => ("Deploy", "to"),
        Action::Disable => ("Remove", "from"),
        Action::Refresh => ("Update", "for"),
    }
}

fn title(action: Action, target: &Target, home: &Path) -> String {
    let place = match &target.project {
        Some(project) => project.strip_prefix(home).map_or_else(
            |_| project.display().to_string(),
            |p| format!("~/{}", p.display()),
        ),
        None => "Home".into(),
    };
    let (verb, to) = words(action);
    format!("{verb} {} {to} {} in {place}", target.group, target.harness)
}

impl Session<'_> {
    pub(super) fn batch(
        &mut self,
        version: u64,
        rows: &[batch::Selection],
        review: Option<String>,
    ) -> Result<Value> {
        ensure!(
            version == self.store.state.version,
            "Library changed. Review this machine again."
        );
        let plan = batch::plan(
            &self.library.home,
            &self.store.state,
            &self.scan(),
            rows,
            self.now,
        )?;
        let title = match rows {
            [row] => title(row.action, &row.target, &self.library.home),
            _ => {
                let mixed = rows.iter().any(|row| row.action != rows[0].action);
                let verb = if mixed {
                    "Change"
                } else {
                    words(rows[0].action).0
                };
                let harnesses = rows
                    .iter()
                    .map(|row| row.target.harness.as_str())
                    .collect::<BTreeSet<_>>();
                format!(
                    "{verb} {} destinations in {}",
                    rows.len(),
                    harnesses.into_iter().collect::<Vec<_>>().join(", ")
                )
            }
        };
        self.review_or_apply(plan, review, title)
    }

    pub(super) fn expire(&mut self) -> Result<Value> {
        let targets = self
            .store
            .state
            .assignments
            .iter()
            .filter(|a| a.expires.is_some_and(|time| time <= self.now))
            .map(|a| a.target.clone())
            .collect::<Vec<_>>();
        for target in targets {
            // A previous expiry may have changed shared claims.
            let title = format!("Expire {} for {}", target.group, target.harness);
            let plan = deploy::plan(
                &self.library.home,
                &self.store.state,
                &self.scan(),
                target,
                Action::Disable,
                &Options::default(),
            )?;
            let review = plan.review.clone();
            recovery::apply(
                &self.store.path,
                &mut self.store.state,
                plan,
                &review,
                title,
            )?;
        }
        self.snapshot()
    }

    pub(super) fn refresh(
        &mut self,
        target: Target,
        adopt: bool,
        exclude: Option<BTreeSet<String>>,
        existing: Choices,
        review: Option<String>,
    ) -> Result<Value> {
        let state = &self.store.state;
        let active = state
            .assignments
            .iter()
            .find(|a| a.target == target)
            .context("This deployment was already removed")?;
        ensure!(
            active.expires.is_none_or(|deadline| deadline > self.now),
            "This deployment expired. Run expire first."
        );
        let exclude = exclude.unwrap_or_else(|| active.exclusions(&state.catalog));
        let options = Options {
            adopt,
            exclude,
            existing,
        };
        self.change(target, Action::Refresh, &options, None, review)
    }

    pub(super) fn switch(
        &mut self,
        target: Target,
        enable: bool,
        options: &Options,
        minutes: Option<u32>,
        review: Option<String>,
    ) -> Result<Value> {
        let action = if enable {
            Action::Enable
        } else {
            Action::Disable
        };
        self.change(target, action, options, minutes, review)
    }

    fn change(
        &mut self,
        target: Target,
        action: Action,
        options: &Options,
        minutes: Option<u32>,
        review: Option<String>,
    ) -> Result<Value> {
        let home = &self.library.home;
        let title = title(action, &target, home);
        let mut plan = deploy::plan(
            home,
            &self.store.state,
            &self.scan(),
            target,
            action,
            options,
        )?;
        if let Some(duration) = minutes {
            ensure!(
                action == Action::Enable && !options.adopt && (1..=10080).contains(&duration),
                "Choose 1 to 10080 minutes without adopting existing resources"
            );
            plan.changes.push(format!(
                "Expires in {duration} minute{} when RigRune checks this machine",
                if duration == 1 { "" } else { "s" }
            ));
            plan.review = deploy::hash(format!("{}-{duration}", plan.review));
            if let Some(assignment) = plan.next.last_mut() {
                assignment.expires = Some(self.now + u64::from(duration) * 60)
            }
        }
        self.review_or_apply(plan, review, title)
    }
}
