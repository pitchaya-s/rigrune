//! Assignment requests share the journal and the request timestamp.
use super::Session;
use crate::{
    Target,
    deploy::{self, Action, batch, recovery},
};
use anyhow::{Context, Result, ensure};
use serde_json::Value;
use std::collections::BTreeSet;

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
        let title = format!(
            "Deploy {} assignments · {}",
            rows.len(),
            rows.iter()
                .map(|s| s.target.harness.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        );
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
            let title = format!("Expire {} · {}", target.group, target.harness);
            let plan = deploy::plan(
                &self.library.home,
                &self.store.state,
                &self.scan(),
                target,
                Action::Disable,
                false,
                &BTreeSet::new(),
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
        review: Option<String>,
    ) -> Result<Value> {
        let state = &self.store.state;
        let active = state
            .assignments
            .iter()
            .find(|a| a.target == target)
            .context("Assignment no longer active")?;
        ensure!(
            active.expires.is_none_or(|deadline| deadline > self.now),
            "Assignment expired. Run expire first."
        );
        let exclude = exclude.unwrap_or_else(|| active.exclusions(&state.catalog));
        self.change(target, Action::Refresh, adopt, &exclude, None, review)
    }

    pub(super) fn switch(
        &mut self,
        target: Target,
        enable: bool,
        adopt: bool,
        exclude: &BTreeSet<String>,
        minutes: Option<u32>,
        review: Option<String>,
    ) -> Result<Value> {
        let action = if enable {
            Action::Enable
        } else {
            Action::Disable
        };
        self.change(target, action, adopt, exclude, minutes, review)
    }

    fn change(
        &mut self,
        target: Target,
        action: Action,
        adopt: bool,
        exclude: &BTreeSet<String>,
        minutes: Option<u32>,
        review: Option<String>,
    ) -> Result<Value> {
        let home = &self.library.home;
        let verb = match action {
            Action::Enable => "Enable",
            Action::Disable => "Disable",
            Action::Refresh => "Update",
        };
        let title = format!(
            "{verb} {} · {} · {}",
            target.group,
            target.harness,
            target.project.as_deref().unwrap_or(home).display()
        );
        let mut plan = deploy::plan(
            home,
            &self.store.state,
            &self.scan(),
            target,
            action,
            adopt,
            exclude,
        )?;
        if let Some(duration) = minutes {
            ensure!(
                action == Action::Enable && !adopt && (1..=10080).contains(&duration),
                "Choose 1 to 10080 minutes without adopting existing resources"
            );
            plan.changes.push(format!(
                "Expires in {duration} minutes when RigRune checks this machine"
            ));
            plan.review = deploy::hash(format!("{}-{duration}", plan.review));
            if let Some(assignment) = plan.next.last_mut() {
                assignment.expires = Some(self.now + u64::from(duration) * 60)
            }
        }
        self.review_or_apply(plan, review, title)
    }
}
