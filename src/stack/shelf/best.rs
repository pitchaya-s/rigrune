//! The single resources that suit a project most.
use super::{
    Fact, Here, Shelf,
    collections::Fit,
    compare::{Level, Look, MAIN},
    inside,
    project::{Project, Reason},
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    path::Path,
};

/// A resource that suits a project by itself.
#[derive(Serialize, Debug)]
pub(crate) struct Best<'a> {
    pub id: &'a str,
    /// The collection to deploy it from.
    pub group: &'a str,
    pub reason: Option<Reason>,
    /// How many percent of the projects with a technology have it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) share: Option<f64>,
    pub(super) with: Option<&'static str>,
    /// Another project that has it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) also: Option<&'a Path>,
}

impl<'a> Shelf<'a> {
    /// The resources that suit a project most, whatever collection they are in.
    pub(super) fn best(
        &self,
        project: &Project,
        looks: &[Look<'a>],
        fits: &[Fit<'a>],
        here: &Here<'a>,
        level: Level,
    ) -> Vec<Best<'a>> {
        struct One<'a, 'b> {
            fact: &'b Fact<'a>,
            look: &'b Look<'a>,
            also: Option<&'a Path>,
            about: &'b str,
            value: f32,
        }
        let mut left = vec![];
        // The next best for each technology, and those that need none.
        let mut close = BTreeMap::<&str, One>::new();
        let mut covered = HashSet::new();
        for (fact, look) in self.facts.iter().zip(looks) {
            let also = here.elsewhere.get(&*fact.item.id).copied();
            let there = here.names.contains(&(fact.item.kind, &*fact.item.name));
            let term = look.found.as_ref().map(|found| &*found.term);
            let Some(about) = term.or(fact.groups.first().copied()) else {
                continue;
            };
            // Someone who has it in another project may want it here too.
            let fits = look.fits(match level {
                // The first few of what there is.
                Level::Few => Level::Normal,
                _ if also.is_some() => Level::Many,
                _ => level,
            });
            if there || fits && look.guide(0.) {
                covered.insert(about);
            }
            if there || here.without.contains(&*fact.item.id) {
                continue;
            }
            let one = One {
                about,
                value: look.value() * if also.is_some() { 1.25 } else { 1. },
                fact,
                look,
                also,
            };
            if fits {
                left.push(one);
            } else if look.fits(Level::Many)
                && close.get(about).is_none_or(|old| old.value < one.value)
            {
                close.insert(about, one);
            }
        }
        // What a project is built on has something to offer for it.
        left.extend(close.into_values().filter(|one| {
            let tech = project.techs.get_key_value(one.about);
            let main = tech.filter(|(_, tech)| tech.weight >= MAIN);
            main.is_some_and(|(name, _)| {
                let names = one.fact.names.iter().map(|(name, _)| name);
                self.telling(one.fact, name)
                    && one.fact.filed.iter().chain(names).any(|n| n == name)
            }) && !covered.contains(one.about)
        }));
        let mut found = vec![];
        let mut names = HashSet::new();
        let mut times = HashMap::<&str, i32>::new();
        let (most, each) = level.best();
        while found.len() < most {
            // A third guide to one thing says less than the first to another.
            let value = |one: &One| {
                let times = times.get(one.about).copied().unwrap_or_default();
                one.value * 0.85f32.powi(times)
            };
            let all = left.iter().enumerate();
            let next = all.max_by(|(_, a), (_, b)| value(a).total_cmp(&value(b)));
            let Some(at) = next.map(|(at, _)| at) else {
                break;
            };
            let One {
                fact,
                look,
                also,
                about,
                ..
            } = left.swap_remove(at);
            if times.get(about).is_some_and(|times| *times >= each) {
                continue;
            }
            // Only one with a name can be in a place.
            if !names.insert((fact.item.kind, &fact.item.name)) {
                continue;
            }
            let Some(group) = self.group(fact, look, fits) else {
                continue;
            };
            *times.entry(about).or_default() += 1;
            // The technology that says most about it, or else the one where
            // most projects have it.
            let mut picks = fits.iter().flat_map(|fit| &fit.picks);
            let pick = picks.find(|one| one.id == fact.item.id);
            let most = f64::from(look.chosen);
            let (share, with) = match pick {
                Some(pick) => (Some(pick.share), pick.with),
                None => (look.with.map(|_| (most * 10.).round() / 10.), look.with),
            };
            found.push(Best {
                id: &fact.item.id,
                group,
                reason: look
                    .found
                    .as_ref()
                    .and_then(|found| project.reason(&found.term)),
                share,
                with,
                also,
            });
        }
        found
    }

    /// The collection to deploy one resource from: the one that is suggested, or
    /// else the one that says most about it.
    fn group(&self, fact: &Fact<'a>, look: &Look<'a>, fits: &[Fit<'a>]) -> Option<&'a str> {
        let fit = fits.iter().find(|fit| {
            let mut groups = fact.groups.iter();
            groups.any(|group| *group == fit.group || inside(group, fit.group))
        });
        let own = || look.found.as_ref()?.groups.first().copied();
        let fit = fit.map(|fit| fit.group);
        fit.or_else(own).or(fact.groups.first().copied())
    }
}
