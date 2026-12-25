//! What a program looks like: as text with `tree`, and as pictures with `render`.

use mosaic_base::base64;
use mosaic_base::json::Json;
use mosaic_base::obj;
use mosaic_base::{Diagnostic, Severity};
use mosaic_tools::stage::{Extent, Play, Refusal, Seen, Stage, Subject, Surroundings};
use mosaic_tools::{Answer, Failure, Style, View, Workspace};

use crate::problems;
use crate::project::{Asked, Project};
use crate::tools::{Arguments, Blocks, Kind, LIMIT, Parameter, ROOM, text};

/// The longest side of a picture in pixels. A long conversation can't take larger ones, and most models only see less of them.
const SIDE: f32 = 2000.0;
/// How many pictures an answer has at most.
const PICTURES: usize = 8;

pub const COMPONENT: Parameter = Parameter {
    name: "component",
    about: "Or an address of the app: `/users/1`. Default: the app",
    kind: Kind::Text,
    needed: false,
};
pub const TEST: Parameter = Parameter {
    name: "test",
    about: "What this test shows at its end, or where it fails: its name. With `component`, only that",
    kind: Kind::Text,
    needed: false,
};
pub const SIZE: Parameter = Parameter {
    name: "size",
    about: "`390x844`, `390` for as high as needed, `390,1280x800` for both",
    kind: Kind::Text,
    needed: false,
};
pub const DARK: Parameter = Parameter {
    name: "dark",
    about: "`true`, or `both` for light and dark",
    kind: Kind::Dark,
    needed: false,
};
pub const PROPS: Parameter = Parameter {
    name: "props",
    about: "Properties. The others get samples",
    kind: Kind::Object,
    needed: false,
};
pub const WITH: Parameter = Parameter {
    name: "with",
    about: "Stand-ins for services: `http=FakeHttp`",
    kind: Kind::Text,
    needed: false,
};
pub const LOCALE: Parameter = Parameter {
    name: "locale",
    about: "Such as `de`",
    kind: Kind::Text,
    needed: false,
};
pub const TEXT_SCALE: Parameter = Parameter {
    name: "text_scale",
    about: "Such as 1.5",
    kind: Kind::Decimal,
    needed: false,
};
pub const SCALE: Parameter = Parameter {
    name: "scale",
    about: "Pixels for each px. Default: 1",
    kind: Kind::Decimal,
    needed: false,
};

/// Everything that is shown, as `mosaic tree` writes it.
pub fn tree(project: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let all = surroundings(arguments)?;
    let (workspace, subject) = shown(project, arguments)?;
    let seen = Seen::look(workspace, &subject, &all);
    let seen = seen.map_err(|refusal| refused(refusal, workspace))?;
    let mut out = seen.text(Style::default());
    if out.len() > ROOM {
        // The end is left out, and that is where the problems are.
        let problems = seen.sights.iter().map(|sight| {
            let height = Some(sight.size.height);
            let title = title(&sight.name, &sight.around, sight.size.width, height);
            format!("{title}\n{}\n", sight.notes.problems_text(Style::default()))
        });
        out = problems.collect::<String>() + &out;
    }
    Ok(text(&out))
}

/// A picture of each window with each of the surroundings, and before it what it shows and what people have to know about it.
pub fn render(project: &mut Project, arguments: &Arguments) -> Result<Blocks, Failure> {
    let all = surroundings(arguments)?;
    if all.len() > PICTURES {
        let message = format!(
            "these are {} pictures, and there is room for {PICTURES}",
            all.len()
        );
        return Err(Failure::usage(message).hint("Ask for fewer sizes at once."));
    }
    let (workspace, subject) = shown(project, arguments)?;
    let pictures = pictures(workspace, &subject, &all);
    pictures.map_err(|refusal| refused(refusal, workspace))
}

fn pictures(
    workspace: &Workspace,
    subject: &Subject,
    all: &[Surroundings],
) -> Result<Blocks, Refusal> {
    let mut blocks = Vec::new();
    let mut last: Option<Play> = None;
    for around in all {
        let play = match &last {
            Some(play) => play.with(workspace, around)?,
            None => Play::new(workspace, subject, around)?,
        };
        let mut stage = Stage::of(play.clone())?;
        last = Some(play);
        // The end of a test can have others than were asked for.
        let around = &stage.play().around.clone();
        for window in stage.windows() {
            stage.session().use_window(window);
            // How high a window is can depend on what is in it, so only now it is known how large the picture gets.
            let (width, height) = stage.size();
            let most = SIDE / width.max(height);
            let mut about = title(&stage.name(), around, width, Some(height));
            if around.scale > most {
                about.push_str(&format!(
                    "\nscale {most:.2}, because a picture has at most {SIDE} pixels on a side. For more, take a smaller `size` or a \
                     `component` that is a part of this"
                ));
            }
            let notes = stage.notes();
            about.push('\n');
            about.push_str(&notes.problems_text(Style::default()));
            about.push_str(&notes.rest_text(Style::default()));
            let mut has_images = false;
            let scene = stage.session().scene();
            scene.each_image(&mut |_| has_images = true);
            if has_images {
                about.push_str("left empty: pictures from files and addresses\n");
            }
            blocks.extend(text(&about));
            let data = base64::encode(&stage.png(around.scale.min(most)));
            blocks.push(obj! { "type" => "image", "mimeType" => "image/png", "data" => data });
        }
        if stage.has_failed_test() {
            // With something else around it, it would only fail again.
            break;
        }
    }
    Ok(blocks)
}

/// `Inbox 390x844, dark`
fn title(name: &str, around: &Surroundings, width: f32, height: Option<f32>) -> String {
    let around = Surroundings {
        size: Some(Extent { width, height }),
        ..around.clone()
    };
    format!("{name} {}", around.describe())
}

/// What is around the program: several for several sizes, or for light and dark.
fn surroundings(arguments: &Arguments) -> Result<Vec<Surroundings>, Failure> {
    let mut given = Vec::new();
    for parameter in [SIZE, DARK, PROPS, WITH, LOCALE, TEXT_SCALE, SCALE] {
        let value = match arguments.get(parameter.name) {
            None | Some(Json::Bool(false)) => continue,
            Some(Json::Str(text)) if parameter.kind == Kind::Dark && text == "false" => continue,
            Some(Json::Str(text)) => text.clone(),
            Some(other) => other.to_string(),
        };
        given.push((parameter.name.replace('_', "-"), value));
    }
    Surroundings::read(
        given
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str())),
    )
}

/// The program, and what to show of it.
fn shown<'a>(
    project: &'a mut Project,
    arguments: &Arguments,
) -> Result<(&'a Workspace, Subject), Failure> {
    let Asked { workspace, file } = project.ask(arguments.text("path"))?;
    let workspace: &Workspace = workspace;
    let component = arguments.text("component");
    if let Some(test) = arguments.text("test") {
        // A component can come with its file, as in `cards.mos:Card`.
        let (file, component) = match component.and_then(|name| name.rsplit_once(':')) {
            Some((path, name)) => {
                let found = workspace.project().find(path);
                (
                    found.or_else(|| workspace.file_at(path.as_ref())),
                    Some(name),
                )
            }
            None => (file, component),
        };
        let place = file.and_then(|file| workspace.place(file));
        let subject = Subject::of_test(workspace, place, component, test)?;
        return Ok((workspace, subject));
    }
    let subject = match (component, file) {
        (None, None) => Subject::of_package(workspace)?,
        (None, Some(file)) => Subject::of_file(workspace, file)?,
        // A name can come with its file, as in `cards.mos:Card`.
        (Some(name), Some(file)) if !name.contains([':', '/']) => {
            let path = &workspace.sources().file(file).path;
            Subject::find(workspace, &format!("{path}:{name}"))?
        }
        (Some(name), _) => Subject::find(workspace, name)?,
    };
    Ok((workspace, subject))
}

fn refused(refusal: Refusal, workspace: &Workspace) -> Failure {
    match refusal {
        Refusal::Failure(failure) => failure,
        Refusal::Errors(view) => {
            let mut report = workspace.report(View {
                limit: LIMIT,
                ..view
            });
            // Warnings are for `check`.
            let is_error = |problem: &&Diagnostic| problem.severity == Severity::Error;
            report.problems.retain(is_error);
            report.omitted = report.errors - report.problems.len();
            report.warnings = 0;
            let problems = problems::text(&report);
            Failure::usage(format!(
                "nothing is shown as long as the program has errors:\n\n{problems}"
            ))
        }
    }
}
