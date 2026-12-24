import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { dirname } from "node:path";

/** A repository that Git finds on this computer under a GitHub address. */
export function repository(home, owner, name, files) {
  const git = (...args) =>
    execFileSync("git", args, { stdio: "ignore", env: { PATH: "/usr/bin" } });
  const remote = `${home}/remote/${name}.git`;
  const work = `${home}/remote/work`;
  git("init", "--bare", "-b", "main", remote);
  writeFileSync(
    home + "/.gitconfig",
    `[url "file://${home}/remote/"]\n  insteadOf = https://github.com/${owner}/\n`,
  );
  git("clone", remote, work);
  for (const [path, body] of Object.entries(files)) {
    mkdirSync(dirname(`${work}/${path}`), { recursive: true });
    writeFileSync(`${work}/${path}`, body);
  }
  git("-C", work, "add", "-A");
  const who = ["-c", "user.name=Demo", "-c", "user.email=demo@example.test"];
  git("-C", work, ...who, "commit", "-m", "Add a collection");
  git("-C", work, "push", "origin", "HEAD:main");
}
