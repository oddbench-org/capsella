//! Repositories made for one test, for the commands that read sources.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// A command that knows neither the settings of the developer nor the
/// repository around the tests.
pub fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"GIT_") {
            command.env_remove(name);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    for role in ["AUTHOR", "COMMITTER"] {
        command.env(format!("GIT_{role}_NAME"), "Sample");
        command.env(format!("GIT_{role}_EMAIL"), "sample@example.com");
    }
    command
}

/// A folder with this repository, `capsella`, and its sources side by side,
/// removed when dropped.
pub struct Sample(pub PathBuf);

impl Sample {
    pub fn empty(name: &str) -> Sample {
        let folder = format!("{}-{name}", std::process::id());
        let sample = Sample(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(folder));
        fs::create_dir(&sample.0).expect("cannot create the sample");
        sample
    }

    pub fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().expect("no parent")).expect("cannot create a folder");
        fs::write(path, text).expect("cannot write a file");
    }

    /// The output of git, which must succeed.
    pub fn git(&self, repository: &str, args: &[&str]) -> String {
        let mut git = command("git");
        git.arg("-C").arg(self.0.join(repository)).args(args);
        let output = git.stderr(Stdio::inherit()).output();
        let output = output.expect("cannot run git");
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8(output.stdout).expect("not UTF-8")
    }

    /// Commits everything that is in the folder of the repository.
    pub fn commit(&self, repository: &str) {
        if !self.0.join(repository).join(".git").exists() {
            let init = ["init", "--quiet", "--template=", "--object-format=sha256"];
            self.git(repository, &init);
        }
        self.git(repository, &["add", "--all"]);
        self.git(repository, &["commit", "--quiet", "--message=Sample"]);
    }
}

impl Drop for Sample {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
