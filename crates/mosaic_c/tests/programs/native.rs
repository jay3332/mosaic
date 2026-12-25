//! Builds programs for a hidden window, and does there what a script says.

use std::path::{Path, PathBuf};
use std::process::Command;

use mosaic_c::whole::{Front, Library, Whole};
use mosaic_c::{Options, Target};
use mosaic_paint::png;

use crate::Step;
use crate::source::Source;

/// Nobody listens there.
const NOWHERE: &str = "http://127.0.0.1:9";

/// How programs are built.
pub struct Native {
    root: PathBuf,
    folder: PathBuf,
    library: Option<PathBuf>,
}

/// A program that was built.
pub struct Made {
    folder: PathBuf,
}

impl Native {
    pub fn new(root: &Path) -> Self {
        Self {
            root: root.to_owned(),
            folder: PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("programs"),
            library: std::env::var_os("MOSAIC_LIBRARY").map(PathBuf::from),
        }
    }

    /// Builds a program that looks after its memory.
    pub fn build(&self, source: &Source) -> Result<Made, String> {
        let options = Options {
            sanitize: true,
            check_core: true,
            ..Options::release(Target::host(), mosaic_ir::Optimize::Balanced)
        };
        let folder = self.folder.join(&source.name);
        std::fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
        let translate =
            |program| mosaic_c::whole::translate(program, &source.sources, &options, None);
        let output = translate(source.program.clone()).map_err(|error| error.to_string())?;
        for file in &output.files {
            std::fs::write(folder.join(&file.name), &file.text).map_err(|e| e.to_string())?;
        }
        let whole = Whole {
            options: &options,
            component: None,
            fronts: &[Front::Hidden],
            library: match &self.library {
                Some(file) => Library::File(file),
                None => Library::Source(&self.root),
            },
            extra: &[],
            link: &[],
            links: &source.links,
            cache: &self.folder.join("cache"),
            program: &folder.join("app"),
        };
        mosaic_c::whole::link(&output, &whole).map_err(|error| error.to_string())?;
        Ok(Made { folder })
    }
}

impl Made {
    /// Nobody has to look at it, because everything was right.
    pub fn remove(self) {
        _ = std::fs::remove_dir_all(self.folder);
    }

    /// Where everything about the program is.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn picture(&self, step: usize) -> PathBuf {
        self.folder.join(format!("{step}.png"))
    }

    /// Does the steps, and gives what came of them, and what is wrong in the end.
    pub fn run(&self, steps: &[Step]) -> Result<(Vec<Step>, String), String> {
        let mut script = String::new();
        for (at, step) in steps.iter().enumerate() {
            // In quotes, because spaces at the ends count.
            let line = match step.line.strip_prefix("type ") {
                Some(text) => format!("type \"{text}\""),
                None => step.line.clone(),
            };
            script.push_str(&format!("{line}\nfinish\ndump\n"));
            if step.picture.is_some() {
                script.push_str(&format!("picture {}\n", self.picture(at).display()));
            }
        }
        let path = self.folder.join("script.txt");
        std::fs::write(&path, script).map_err(|e| e.to_string())?;
        let done = Command::new(self.folder.join("app"))
            .env("MOSAIC_SCRIPT", &path)
            .env("MOSAIC_SIZE", "800x600@1")
            .env("UBSAN_OPTIONS", "print_stacktrace=1")
            // There is no network for tests.
            .envs(
                ["HTTPS_PROXY", "HTTP_PROXY", "https_proxy", "http_proxy"]
                    .map(|name| (name, NOWHERE)),
            )
            .env_remove("NO_PROXY")
            .env_remove("no_proxy")
            .output()
            .map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&done.stdout);
        let errors = String::from_utf8_lossy(&done.stderr).into_owned();
        _ = std::fs::write(self.folder.join("out.txt"), text.as_bytes());
        _ = std::fs::write(self.folder.join("err.txt"), &errors);
        let mut found: Vec<Step> = Vec::new();
        let mut in_tree = false;
        for line in text.lines() {
            match line.strip_prefix("> ") {
                Some("finish") => {}
                Some("dump") => in_tree = true,
                Some(line) if line.starts_with("picture ") => {
                    let picture = std::fs::read(self.picture(found.len() - 1)).ok();
                    let picture = picture.and_then(|file| png::decode(&file).ok());
                    if let Some(step) = found.last_mut() {
                        step.picture = picture;
                    }
                }
                Some(line) => {
                    in_tree = false;
                    found.push(Step {
                        line: line.to_owned(),
                        ..Step::default()
                    });
                }
                None => match found.last_mut() {
                    Some(step) if in_tree => {
                        step.tree.push_str(line);
                        step.tree.push('\n');
                    }
                    Some(step) => step.printed.push(line.to_owned()),
                    None => {}
                },
            }
        }
        // `stopped: list.index: the message, at file.mos:12 in turn 3`
        if found.is_empty() {
            // It didn't get as far as the first line.
            found.extend(steps.first().map(|step| Step {
                line: step.line.clone(),
                ..Step::default()
            }));
        }
        let stop = errors
            .lines()
            .find_map(|line| line.strip_prefix("stopped: "));
        if let (Some(stop), Some(last)) = (stop, found.last_mut()) {
            let end = stop.rfind(", at ").or_else(|| stop.rfind(" in turn "));
            last.stopped = Some(stop[..end.unwrap_or(stop.len())].to_owned());
            last.tree.clear();
            return Ok((found, String::new()));
        }
        let end = if done.status.success() && errors.is_empty() {
            String::new()
        } else {
            let first: Vec<&str> = errors.lines().take(12).collect();
            format!("{}\n{}", done.status, first.join("\n"))
        };
        Ok((found, end))
    }
}
