//! The collections that suit a project, and what of them.
use super::{
    super::{
        choices::{self, Pick},
        reader::{self, Stack},
        words::{common, named},
    },
    ENOUGH, Found, Here, Shelf,
    best::Best,
    compare::{Level, Way},
    inside,
    project::{Project, Reason},
};
use crate::catalog::Memberships;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// A collection that suits a project.
#[derive(Debug)]
pub(crate) struct Fit<'a> {
    pub group: &'a str,
    /// The ones that matter most come first.
    pub reasons: Vec<Reason>,
    /// What fits, when that isn't everything.
    pub only: Option<BTreeSet<&'a str>>,
    /// What public projects choose, the most chosen first.
    pub picks: Vec<Chosen<'a>>,
}

/// A resource that public projects choose.
#[derive(Serialize, Debug)]
pub(crate) struct Chosen<'a> {
    pub id: &'a str,
    /// How many percent of the projects with that technology have it.
    pub(super) share: f64,
    pub(super) with: Option<&'static str>,
    #[serde(skip)]
    topic: bool,
}

#[derive(Default)]
struct Match<'a> {
    /// The technologies it's for.
    names: Vec<String>,
    /// Others that something in it is a guide to.
    guides: Vec<String>,
    only: Option<BTreeSet<&'a str>>,
}

impl<'a> Shelf<'a> {
    /// The picks that the library has, by collection, and those it doesn't.
    /// The ones in `here` come first, then what all of `whole` is for.
    fn shelve(
        &self,
        picks: Vec<Pick>,
        here: &BTreeSet<&str>,
        whole: &BTreeSet<&'a str>,
        project: Option<&Project>,
    ) -> (BTreeMap<&'a str, Vec<Chosen<'a>>>, Vec<Pick>) {
        let within = |group: &str, folder: &str| group == folder || inside(group, folder);
        let has = |name: &str| project.is_none_or(|project| project.has(name));
        // Its collection is about something else.
        let away = |group: &&str| {
            let names = &self.labels[group][0].names;
            let lacks = |name: &String| self.known.contains(name) && !has(name) && !common(name);
            !names.is_empty() && names.iter().all(lacks)
        };
        let mut absent = vec![];
        let mut left = vec![];
        for pick in picks {
            if let Some(at) = self.owned.at(pick.choice) {
                if self.facts[at].groups.iter().any(away) {
                    continue;
                }
                let groups = self.facts[at].groups.iter().map(|group| {
                    let mut folders = whole.iter();
                    folders.find(|f| within(group, f)).unwrap_or(group)
                });
                left.push((at, groups.copied().collect::<BTreeSet<_>>(), pick));
            } else if pick.choice.offer(has) && !self.owned.named(pick.choice) {
                absent.push(pick);
            }
        }
        let mut found = BTreeMap::new();
        loop {
            let mut sums = BTreeMap::<&'a str, f64>::new();
            for (_, groups, pick) in &left {
                for group in groups {
                    *sums.entry(group).or_default() += pick.share;
                }
            }
            let rank = |group: &str| {
                let there = here.iter().any(|folder| within(group, folder));
                (there, whole.contains(group))
            };
            let best = sums.iter().max_by(|(a, x), (b, y)| {
                let first = rank(a).cmp(&rank(b)).then(x.total_cmp(y));
                first.then(b.cmp(a))
            });
            let Some(group) = best.map(|(group, _)| *group) else {
                break;
            };
            let (some, rest) = left
                .into_iter()
                .partition(|(_, all, _)| all.contains(group));
            left = rest;
            let some: Vec<(usize, BTreeSet<&str>, Pick)> = some;
            let some = some.into_iter().map(|(at, _, pick)| Chosen {
                id: &self.facts[at].item.id,
                share: pick.share,
                with: pick.with,
                topic: pick.choice.topic(),
            });
            found.insert(group, some.collect());
        }
        (found, absent)
    }

    /// What suits any project.
    pub fn everywhere(&self, here: &Here<'a>, level: Level) -> Found<'a> {
        let mut every = choices::everywhere();
        if level == Level::Few {
            every.retain(|pick| pick.share >= 6.);
        }
        let (some, absent) = self.shelve(every, &here.groups, &BTreeSet::new(), None);
        let best = some.iter().flat_map(|(group, picks)| {
            let picks = picks.iter().map(|pick| (pick.share, *group, pick.id));
            picks.collect::<Vec<_>>()
        });
        let mut best = best.collect::<Vec<_>>();
        best.sort_by(|a, b| b.0.total_cmp(&a.0));
        let best = best.into_iter().map(|(share, group, id)| Best {
            id,
            group,
            reason: None,
            share: Some(share),
            with: None,
            also: None,
        });
        let best = best.filter(|one| {
            let item = self.facts[self.index[one.id]].item;
            !here.names.contains(&(item.kind, &*item.name))
        });
        let best = best.collect();
        let fits = some.into_iter().map(|(group, picks)| Fit {
            group,
            reasons: vec![],
            only: Some(picks.iter().map(|one| one.id).collect()),
            picks,
        });
        let mut fits = fits.collect::<Vec<_>>();
        fits.sort_by(|a, b| b.picks[0].share.total_cmp(&a.picks[0].share));
        Found {
            best,
            fits,
            absent,
            missing: vec![],
        }
    }

    /// What suits a project that has the collections `here`.
    pub fn suit(
        &self,
        stack: &Stack,
        members: &'a Memberships,
        here: &Here<'a>,
        level: Level,
    ) -> Found<'a> {
        let project = Project::new(stack);
        let mut picks = choices::picks(project.techs.keys(), |name| project.has(name));
        let looks = self.look(&project, &picks);
        picks.retain(|pick| {
            let at = self.owned.at(pick.choice);
            at.is_none_or(|at| looks[at].fits(level))
        });
        let mut fits = BTreeMap::<&'a str, Match<'a>>::new();
        for (group, labels) in &self.labels {
            let mut names = labels[0].whole(&project);
            // One package of a cloud, or of a family like TanStack, is no
            // reason for all that there is about it.
            names.retain(|name| {
                let tech = project.techs.get(name);
                let cloud = tech.is_some_and(|tech| reader::kind(&tech.name) == Some("cloud"));
                level == Level::Many || !cloud && !project.wide.contains(name)
            });
            // "Salesforce/React" isn't for every project with React.
            let away =
                |name: &String| self.known.contains(name) && !project.has(name) && !common(name);
            let mut above = labels[1..].iter().flat_map(|label| &label.names);
            let full = members.get(*group).is_some_and(|all| !all.is_empty());
            if !names.is_empty() && full && !above.any(away) {
                fits.entry(group).or_default().names = names;
            }
        }
        // A collection brings the ones in it along.
        let all = fits.keys().copied().collect::<Vec<_>>();
        fits.retain(|group, _| !all.iter().any(|folder| inside(group, folder)));

        let whole = fits.values().flat_map(|fit| fit.names.clone());
        let whole = whole.collect::<HashSet<_>>();
        let mut about = whole.clone();
        let (mut picks, absent) = self.shelve(
            picks,
            &here.groups,
            &fits.keys().copied().collect(),
            Some(&project),
        );
        for pick in picks.values().flatten() {
            about.extend(pick.with.map(named));
        }
        let mut parts = vec![];
        for (fact, look) in self.facts.iter().zip(&looks) {
            let Some(found) = look.found.clone() else {
                continue;
            };
            about.insert(found.term.clone());
            let mut known = fits.iter_mut().filter(|(_, fit)| fit.only.is_none());
            let known = known.find(|(folder, _)| {
                let mut groups = found.groups.iter();
                groups.any(|group| group == *folder || inside(group, folder))
            });
            if let Some((_, fit)) = known {
                if found.way == Way::Guide {
                    fit.guides.push(found.term);
                }
                continue;
            }
            let Some(group) = found.groups.first() else {
                continue;
            };
            let named = self.labels[group][0].parts.contains(&found.term);
            let guide = found.way != Way::Topic && found.score >= ENOUGH;
            if whole.contains(&found.term) {
                continue;
            }
            if named || guide {
                let fit = fits.entry(group).or_default();
                fit.names.push(found.term);
                fit.only.get_or_insert_default().insert(found.id);
            } else if fact.names.iter().any(|(name, _)| *name == found.term) {
                parts.push((*group, found));
            }
        }
        // "vite-v8" comes along with a guide to Vite.
        for (group, found) in parts {
            let fit = fits.get_mut(group);
            if let Some(fit) = fit.filter(|fit| fit.names.contains(&found.term)) {
                fit.only.get_or_insert_default().insert(found.id);
            }
        }
        for group in picks.keys() {
            fits.entry(group).or_default();
        }

        // Several that suit it by themselves are a reason to show where they are.
        let mut others = BTreeMap::<&'a str, Vec<_>>::new();
        for (fact, look) in self.facts.iter().zip(&looks) {
            let there = |group: &&str| {
                let mut folders = fits.keys();
                folders.any(|folder| folder == group || inside(group, folder))
            };
            if !look.fits(level) || fact.groups.iter().any(there) {
                continue;
            }
            let own = look.found.as_ref().map_or(&fact.groups, |one| &one.groups);
            if let Some(group) = own.first() {
                others.entry(group).or_default().push((fact, look));
            }
        }
        for (group, some) in others.into_iter().filter(|(_, some)| some.len() > 1) {
            let found = some.iter().filter_map(|(_, look)| look.found.as_ref());
            let names = found.map(|found| found.term.clone()).collect();
            let only = some.iter().map(|(fact, _)| &*fact.item.id).collect();
            let fit = Match {
                names,
                only: Some(only),
                ..Default::default()
            };
            fits.insert(group, fit);
        }

        let look = |id: &str| self.index.get(id).map(|at| (&self.facts[*at], &looks[*at]));
        // What names something else that the project doesn't use.
        let away = |id: &str| look(id).is_some_and(|(fact, _)| self.away(fact, &project));
        let suits = |id: &str| look(id).is_some_and(|(_, look)| look.fits(level));
        let mut found = vec![];
        for (group, fit) in fits {
            let picks = picks.remove(group).unwrap_or_default();
            let mut reasons: Vec<Reason> = vec![];
            let chosen = picks.iter().filter_map(|one| Some(named(one.with?)));
            for (names, sort) in [
                (&chosen.collect(), false),
                (&fit.names, true),
                (&fit.guides, true),
            ] {
                let all = names.iter().filter_map(|name| project.reason(name));
                let mut all = all.collect::<Vec<_>>();
                if sort {
                    all.sort_by(|a, b| b.weight.total_cmp(&a.weight));
                }
                for reason in all {
                    let same = |r: &Reason| (&r.what, &r.file) == (&reason.what, &reason.file);
                    if !reasons.iter().any(same) {
                        reasons.push(reason);
                    }
                }
            }
            let all = members.get(group).into_iter().flat_map(BTreeMap::keys);
            let all = all.map(String::as_str).collect::<BTreeSet<_>>();
            let own = fit.only.is_none() && !fit.names.is_empty();
            // One about a topic, such as design, when many choose from it.
            let without = picks.iter().filter(|one| one.topic);
            let without = without.map(|one| 1. - one.share / 100.);
            let often = level == Level::Many && without.product::<f64>() <= 0.8;
            let mut some = fit.only.unwrap_or_default();
            if own || often {
                some.extend(all.iter().copied().filter(|id| !away(id)));
            }
            some.extend(all.iter().copied().filter(|id| !away(id) && suits(id)));
            if level == Level::Few {
                some.retain(|id| suits(id));
            }
            some.extend(picks.iter().map(|one| one.id));
            if some.is_empty() {
                continue;
            }
            // The best few say more than how many there are.
            let values = some.iter().filter_map(|id| Some(look(id)?.1.value()));
            let mut values = values.collect::<Vec<_>>();
            values.sort_by(|a, b| b.total_cmp(a));
            let value = values.iter().take(3).sum::<f32>();
            let fit = Fit {
                group,
                reasons,
                only: (some != all).then_some(some),
                picks,
            };
            found.push((value, fit));
        }
        found.sort_by(|(a, _), (b, _)| b.total_cmp(a));
        let found = found.into_iter().map(|(_, fit)| fit).collect::<Vec<_>>();
        let mut seen = HashSet::new();
        let missing = stack.techs.iter().map(|tech| named(tech.name));
        let missing = missing.filter(|term| !about.contains(term) && seen.insert(term.clone()));
        Found {
            best: self.best(&project, &looks, &found, here, level),
            missing: missing.filter_map(|term| project.reason(&term)).collect(),
            fits: found,
            absent,
        }
    }
}
