//! Assignment requests share the journal and the request timestamp.
use super::{Session, profiles, suggest};
use crate::{
    Target,
    deploy::{self, Action, Choices, Options, batch, recovery},
    inventory::Inventory,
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

fn place(target: &Target, home: &Path) -> String {
    match &target.project {
        Some(project) => project.strip_prefix(home).map_or_else(
            |_| project.display().to_string(),
            |p| format!("~/{}", p.display()),
        ),
        None => "Home".into(),
    }
}

fn title(action: Action, target: &Target, home: &Path) -> String {
    let (verb, to) = words(action);
    format!(
        "{verb} {} {to} {} in {}",
        target.group,
        target.harness,
        place(target, home)
    )
}

/// Names what the rows have in common and counts the rest, such as "Deploy
/// Review to Codex and Kiro in 2 places".
fn batch_title(rows: &[batch::Selection], home: &Path) -> String {
    let distinct = |of: &dyn Fn(&batch::Selection) -> String| {
        let mut seen = vec![];
        for value in rows.iter().map(of) {
            if !seen.contains(&value) {
                seen.push(value)
            }
        }
        seen
    };
    let listed = |mut names: Vec<String>, most: usize, noun: &str| match names.len() {
        n if n > most => format!("{n} {noun}"),
        0 | 1 => names.concat(),
        _ => {
            let last = names.pop().unwrap_or_default();
            format!("{} and {last}", names.join(", "))
        }
    };
    let (verb, to) = if rows.iter().any(|row| row.action != rows[0].action) {
        ("Change", "for")
    } else {
        words(rows[0].action)
    };
    format!(
        "{verb} {} {to} {} in {}",
        listed(distinct(&|row| row.target.group.clone()), 2, "collections"),
        listed(distinct(&|row| row.target.harness.clone()), 3, "harnesses"),
        listed(distinct(&|row| place(&row.target, home)), 1, "places")
    )
}

impl Session<'_> {
    pub(super) fn batch(
        &mut self,
        version: u64,
        rows: &[batch::Selection],
        projects: &[suggest::Choice],
        review: Option<String>,
    ) -> Result<Value> {
        ensure!(
            version == self.store.state.version,
            "Library changed. Review this machine again."
        );
        let inv = self.scan();
        if !projects.is_empty() {
            return self.arrange(&inv, rows, projects, review);
        }
        let state = &self.store.state;
        let plan = batch::plan(&self.library.home, state, &inv, rows, self.now)?;
        let title = if let Some(review) = &review
            && let members = state.catalog.resolve(&inv, &self.library.home)?
            && let Some(name) = profiles::switching(state, &members, rows)
        {
            self.chose(&name, review);
            format!("Switch to {name}")
        } else if let [row] = rows {
            title(row.action, &row.target, &self.library.home)
        } else {
            batch_title(rows, &self.library.home)
        };
        self.review_or_apply(plan, review, title)
    }

    /// Give projects their collections, and deploy those.
    fn arrange(
        &mut self,
        inv: &Inventory,
        rows: &[batch::Selection],
        projects: &[suggest::Choice],
        review: Option<String>,
    ) -> Result<Value> {
        let (home, state) = (&self.library.home, &mut self.store.state);
        let title = suggest::title(state, projects);
        let first = suggest::arrange(home, state, inv, projects)?;
        let plan = if rows.is_empty() {
            let next = state.assignments.clone();
            let mut plan = deploy::Plan {
                next,
                ..Default::default()
            };
            crate::compat::sync(home, state, inv, &mut plan)?;
            plan
        } else {
            batch::plan(home, state, inv, rows, self.now)?
        };
        self.review_or_apply(suggest::join(first, plan, projects)?, review, title)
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
            let mut plan = deploy::plan(
                &self.library.home,
                &self.store.state,
                &self.scan(),
                target,
                Action::Disable,
                &Options::default(),
            )?;
            plan.follow(&self.store.state.catalog)?;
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
