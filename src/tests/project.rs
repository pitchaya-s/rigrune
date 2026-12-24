//! Projects with an `apm.yml`. These only have resources of their own, so
//! nothing here goes online.
use super::*;
use crate::package::project::Request as Project;

fn project(f: &Fixture, name: &str, skill: &str) -> Result<PathBuf> {
    let folder = f._tmp.path().join(name);
    fs::create_dir_all(&folder)?;
    fs::write(folder.join("apm.yml"), format!("name: {name}\n"))?;
    write(&folder, skill)?;
    Ok(folder)
}

fn write(folder: &Path, skill: &str) -> Result<()> {
    let dir = folder.join(".apm/skills/style");
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("SKILL.md"), skill)?;
    Ok(())
}

/// Install what a project asks for, and say how each resource was before.
fn install(f: &Fixture, folder: &Path) -> Result<Vec<String>> {
    let request = |review| {
        f.lib.execute(Request::Project(Project::Install {
            folder: folder.into(),
            group: None,
            review,
        }))
    };
    let plan = request(None)?;
    request(Some(plan["review"].as_str().unwrap().into()))?;
    let items = plan["items"].as_array().unwrap().iter();
    Ok(items
        .map(|item| item["state"].as_str().unwrap().to_owned())
        .collect())
}

/// The text of the skill in a collection, and how many copies there are.
fn skill(f: &Fixture, group: &str) -> Result<(Option<String>, usize)> {
    let scan = f.lib.execute(Request::Scan)?;
    let all = scan["inventory"]["items"].as_array().unwrap().iter();
    let all = all.filter(|r| r["name"] == "style").collect::<Vec<_>>();
    let members = scan["memberships"][group].as_object();
    let mut here = all
        .iter()
        .filter(|r| members.is_some_and(|m| m.contains_key(r["id"].as_str().unwrap())));
    let text = here.next().map(|r| {
        let path = Path::new(r["path"].as_str().unwrap());
        fs::read_to_string(path.join("SKILL.md"))
    });
    assert!(here.next().is_none(), "Two copies in {group}");
    Ok((text.transpose()?, all.len()))
}

#[test]
fn projects_share_a_copy_until_one_of_them_changes() -> Result<()> {
    let f = Fixture::new()?;
    let (a, b) = (project(&f, "a", "one")?, project(&f, "b", "one")?);
    assert_eq!(install(&f, &a)?, ["new"]);
    assert_eq!(install(&f, &b)?, ["new"]);
    assert_eq!(skill(&f, "a")?, (Some("one".into()), 1));
    assert_eq!(skill(&f, "b")?, (Some("one".into()), 1));

    write(&a, "two")?;
    assert_eq!(install(&f, &a)?, ["updated"]);
    assert_eq!(skill(&f, "a")?, (Some("two".into()), 2));
    assert_eq!(skill(&f, "b")?, (Some("one".into()), 2));

    // The other one follows, and nobody needs the first copy any more.
    write(&b, "two")?;
    assert_eq!(install(&f, &b)?, ["updated"]);
    assert_eq!(skill(&f, "a")?, (Some("two".into()), 1));
    assert_eq!(skill(&f, "b")?, (Some("two".into()), 1));

    fs::remove_dir_all(a.join(".apm"))?;
    assert!(install(&f, &a)?.is_empty());
    assert_eq!(skill(&f, "a")?, (None, 1));
    assert_eq!(skill(&f, "b")?, (Some("two".into()), 1));
    Ok(())
}

#[test]
fn a_project_never_replaces_what_someone_changed() -> Result<()> {
    let f = Fixture::new()?;
    let a = project(&f, "a", "one")?;
    install(&f, &a)?;
    let scan = f.lib.execute(Request::Scan)?;
    let mut all = scan["inventory"]["items"].as_array().unwrap().iter();
    let mine = all.find(|r| r["name"] == "style").unwrap()["path"]
        .as_str()
        .unwrap();
    fs::write(Path::new(mine).join("SKILL.md"), "mine")?;
    assert_eq!(install(&f, &a)?, ["edited"]);
    write(&a, "two")?;
    assert_eq!(install(&f, &a)?, ["edited"]);
    fs::remove_dir_all(a.join(".apm"))?;
    install(&f, &a)?;
    assert_eq!(skill(&f, "a")?, (Some("mine".into()), 1));

    // Saving hands the change on, and leaves the file's own words alone.
    fs::write(a.join("apm.yml"), "# Ours\nname: a # short\n")?;
    let save = |review| {
        f.lib.execute(Request::Project(Project::Save {
            folder: a.clone(),
            group: "a".into(),
            harnesses: BTreeSet::new(),
            review,
        }))
    };
    let review = save(None)?["review"].as_str().unwrap().to_owned();
    save(Some(review))?;
    let saved = fs::read_to_string(a.join(".apm/skills/style/SKILL.md"))?;
    assert_eq!(saved, "mine");
    let manifest = fs::read_to_string(a.join("apm.yml"))?;
    assert!(manifest.starts_with("# Ours\nname: a # short\n"));
    assert_eq!(install(&f, &a)?, ["same"]);
    Ok(())
}

#[test]
fn saving_never_follows_links_out_of_a_project() -> Result<()> {
    let f = Fixture::new()?;
    let outside = f._tmp.path().join("outside");
    fs::create_dir(&outside)?;
    symlink(&outside, f.project.join(".apm"))?;
    let saved = f.lib.execute(Request::Project(Project::Save {
        folder: f.project.clone(),
        group: "Shared".into(),
        harnesses: BTreeSet::new(),
        review: None,
    }));
    assert!(saved.is_err());
    assert_eq!(fs::read_dir(&outside)?.count(), 0);
    Ok(())
}
