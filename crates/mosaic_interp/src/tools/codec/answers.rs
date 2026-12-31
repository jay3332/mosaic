//! What a program hears from outside.

use mosaic_paint::Numbers;
use mosaic_scene::Picture;

use super::*;

fn trap(trap: &Trap) -> Json {
    list([trap.code().name().into(), trap.message().into()])
}

fn read_trap(json: &Json) -> Option<Trap> {
    let [code, message] = json.as_arr()? else {
        return None;
    };
    let code = code.as_str()?;
    let code = Code::from_name(code)?;
    Some(Trap::new(code, message.as_str()?))
}

fn result<T, E>(result: &Result<T, E>, ok: impl Fn(&T) -> Json, bad: impl Fn(&E) -> Json) -> Json {
    match result {
        Ok(value) => obj! { "ok" => ok(value) },
        Err(error) => obj! { "error" => bad(error) },
    }
}

fn read_result<T, E>(
    json: &Json,
    ok: impl Fn(&Json) -> Option<T>,
    bad: impl Fn(&Json) -> Option<E>,
) -> Option<Result<T, E>> {
    match json.get("ok") {
        Some(value) => ok(value).map(Ok),
        None => bad(json.get("error")?).map(Err),
    }
}

fn value(value: &Value) -> Json {
    Data::untyped(value).map_or(Json::Null, |data| list([data.to_json()]))
}

fn read_value(json: &Json) -> Option<Value> {
    Data::from_json(json.as_arr()?.first()?)?.to_untyped()
}

pub(in crate::tools) fn outside(outside: &Outside) -> Json {
    let one = |kind: &str, value: Json| list([kind.into(), value]);
    match outside {
        Outside::Epoch(at) => one("epoch", num(*at)),
        Outside::UtcOffset(by) => one("utc_offset", num(*by)),
        Outside::Random(number) => one("random", num(*number)),
        // It stays here: whoever reads the file gets something else.
        Outside::Fresh(secret) => one("fresh", secret.is_some().into()),
        Outside::Door(port) => one("door", u32::from(port.unwrap_or(0)).into()),
        Outside::Started(done) => one("started", result(done, |()| Json::Null, trap)),
        Outside::Finished(call, id, answer) => list([
            "finished".into(),
            (*call).into(),
            (*id).into(),
            self::answer(answer),
        ]),
        Outside::Stored(text) => one("stored", text.as_deref().into()),
        Outside::StorageProblem(change, problem) => list([
            "storage_problem".into(),
            (*change).into(),
            problem.map(storage_problem).into(),
        ]),
        Outside::Copied(done) => one("copied", (*done).into()),
        Outside::Axes(axes) => {
            let numbers = axes.sticks.iter().chain(&axes.triggers).map(|n| num(*n));
            one("axes", list(numbers.chain([axes.held.into()])))
        }
        Outside::Arguments(all) => {
            let all = all.iter().map(|word| word.as_str().into());
            one("arguments", list(all.collect::<Vec<Json>>()))
        }
        Outside::IsSo(is_so) => one("is_so", (*is_so).into()),
        Outside::Left(left) => one("left", (*left).into()),
        Outside::Name(name) => one("name", name.as_str().into()),
        Outside::Language(language) => one("language", language.as_str().into()),
        Outside::Matches(done) => one("matches", result(done, |same| (*same).into(), trap)),
        Outside::Picture(None) => one("picture", Json::Null),
        Outside::Picture(Some(Picture {
            numbers: Some(numbers),
            ..
        })) => {
            let bytes = numbers.values().iter().flat_map(|v| v.to_le_bytes());
            let bytes = hex(&bytes.collect::<Vec<_>>());
            one("picture", list([numbers.width().into(), bytes.into()]))
        }
        Outside::Picture(Some(picture)) => {
            let pixels = picture.image.pixmap();
            let bytes = pixels.pixels().iter().flat_map(|p| p.to_ne_bytes());
            let mut parts = vec![
                pixels.width().into(),
                pixels.height().into(),
                size(picture.size),
                hex(&bytes.collect::<Vec<_>>()).into(),
            ];
            parts.extend(picture.drawing.as_ref().map(|file| hex(file).into()));
            one("picture", list(parts))
        }
        Outside::Foreign(done) => one("foreign", result(done, value, trap)),
        Outside::Lost(why) => one("lost", why.as_str().into()),
    }
}

pub(in crate::tools) fn read_outside(json: &Json) -> Option<Outside> {
    let (kind, rest) = json.as_arr()?.split_first()?;
    let first = rest.first()?;
    Some(match kind.as_str()? {
        "epoch" => Outside::Epoch(read_num(first)?),
        "utc_offset" => Outside::UtcOffset(read_num(first)?),
        "random" => Outside::Random(read_num(first)?),
        "door" => Outside::Door(first.as_i64()?.try_into().ok().filter(|port| *port != 0)),
        "fresh" => Outside::Fresh(first.as_bool()?.then(|| HIDDEN.to_owned())),
        "started" => Outside::Started(read_result(first, |_| Some(()), read_trap)?),
        "finished" => Outside::Finished(
            first.as_i64()?.try_into().ok()?,
            rest.get(1)?.as_i64()?.try_into().ok()?,
            read_answer(rest.get(2)?)?,
        ),
        "stored" => Outside::Stored(text(first)),
        "storage_problem" => {
            let problem = match rest.get(1)? {
                Json::Null => None,
                problem => Some(read_storage_problem(problem)?),
            };
            Outside::StorageProblem(first.as_i64()?.try_into().ok()?, problem)
        }
        "copied" => Outside::Copied(first.as_bool()?),
        "axes" => {
            let [numbers @ .., held] = first.as_arr()? else {
                return None;
            };
            let numbers: Vec<f64> = numbers.iter().filter_map(read_num).collect();
            let (sticks, triggers) = numbers.split_first_chunk()?;
            Outside::Axes(PadAxes {
                sticks: *sticks,
                triggers: triggers.try_into().ok()?,
                held: held.as_i64()?.try_into().ok()?,
            })
        }
        "arguments" => Outside::Arguments(first.as_arr()?.iter().filter_map(text).collect()),
        "is_so" => Outside::IsSo(first.as_bool()?),
        "left" => Outside::Left(first.as_i64()?.try_into().ok()?),
        "name" => Outside::Name(string(first)?),
        "language" => Outside::Language(string(first)?),
        "matches" => Outside::Matches(read_result(first, Json::as_bool, read_trap)?),
        "picture" => Outside::Picture(match first.as_arr() {
            Some([width, height, size, bytes, drawing @ ..]) => {
                let mut picture = outside::picture(
                    read_count(width)?,
                    read_count(height)?,
                    read_size(size)?,
                    &from_hex(bytes.as_str()?)?,
                )?;
                if let [file] = drawing {
                    picture.drawing = Some(from_hex(file.as_str()?)?.into());
                }
                Some(picture)
            }
            Some([width, bytes]) => {
                let bytes = from_hex(bytes.as_str()?)?;
                let values = bytes.as_chunks().0.iter().map(|v| f32::from_le_bytes(*v));
                let numbers = Numbers::new(read_count(width)?, values.collect())?;
                Some(Picture::of_numbers(numbers))
            }
            _ => None,
        }),
        "foreign" => Outside::Foreign(read_result(first, read_value, read_trap)?),
        "lost" => Outside::Lost(string(first)?),
        _ => return None,
    })
}

fn pairs(pairs: &[(Str, Str)]) -> Json {
    list(
        pairs
            .iter()
            .map(|(name, value)| list([(&**name).into(), (&**value).into()])),
    )
}

fn read_pairs(json: &Json) -> Option<Vec<(Str, Str)>> {
    let pairs = read_named(json, text)?;
    Some(pairs.into_iter().map(|(a, b)| (Str::new(&a), b)).collect())
}

fn file_failure(failure: &FileFailure) -> Json {
    match failure {
        FileFailure::NotFound => "not_found".into(),
        FileFailure::Denied => "denied".into(),
        FileFailure::AlreadyExists => "already_exists".into(),
        FileFailure::Other(why) => list([why.as_str().into()]),
    }
}

fn read_file_failure(json: &Json) -> Option<FileFailure> {
    Some(match json.as_str() {
        Some("not_found") => FileFailure::NotFound,
        Some("denied") => FileFailure::Denied,
        Some("already_exists") => FileFailure::AlreadyExists,
        _ => FileFailure::Other(string(json.as_arr()?.first()?)?),
    })
}

fn storage_problem(problem: StorageProblem) -> Json {
    match problem {
        StorageProblem::Full => "full".into(),
        StorageProblem::Refused => "refused".into(),
    }
}

fn read_storage_problem(json: &Json) -> Option<StorageProblem> {
    Some(match json.as_str()? {
        "full" => StorageProblem::Full,
        "refused" => StorageProblem::Refused,
        _ => return None,
    })
}

fn http_failure(failure: &HttpFailure) -> Json {
    match failure {
        HttpFailure::Offline => "offline".into(),
        HttpFailure::Timeout => "timeout".into(),
        HttpFailure::Other(why) => list([why.as_str().into()]),
    }
}

fn read_http_failure(json: &Json) -> Option<HttpFailure> {
    Some(match json.as_str() {
        Some("offline") => HttpFailure::Offline,
        Some("timeout") => HttpFailure::Timeout,
        _ => HttpFailure::Other(string(json.as_arr()?.first()?)?),
    })
}

fn converted(made: &Converted) -> Json {
    list([made.width.into(), hex(&made.data).into()])
}

fn read_converted(json: &Json) -> Option<Converted> {
    let [width, data] = json.as_arr()? else {
        return None;
    };
    Some(Converted {
        width: width.as_i64()?.try_into().ok()?,
        data: from_hex(data.as_str()?)?,
    })
}

fn picture_failure(failure: &PictureFailure) -> Json {
    match failure {
        PictureFailure::Unknown => "unknown".into(),
        PictureFailure::TooLarge => "too large".into(),
        PictureFailure::Broken(why) => list([why.as_str().into()]),
    }
}

fn read_picture_failure(json: &Json) -> Option<PictureFailure> {
    Some(match json.as_str() {
        Some("unknown") => PictureFailure::Unknown,
        Some("too large") => PictureFailure::TooLarge,
        _ => PictureFailure::Broken(string(json.as_arr()?.first()?)?),
    })
}

fn socket(news: &SocketNews) -> Json {
    match news {
        SocketNews::Open => list(["open".into()]),
        SocketNews::Offline => list(["offline".into()]),
        SocketNews::Refused(status) => list(["refused".into(), u32::from(*status).into()]),
        SocketNews::Failed(why) => list(["failed".into(), why.as_str().into()]),
        SocketNews::Impossible(why) => list(["impossible".into(), why.as_str().into()]),
        SocketNews::Text(text) => list(["text".into(), (&**text).into()]),
        SocketNews::Bytes(bytes) => list(["bytes".into(), hex(bytes).into()]),
        SocketNews::Closed(code, why) => list([
            "closed".into(),
            u32::from(*code).into(),
            why.as_str().into(),
        ]),
        SocketNews::Done => list(["done".into()]),
    }
}

fn pad(news: &PadNews) -> Json {
    match news {
        PadNews::Came {
            pad,
            kind,
            name,
            can_rumble,
        } => list([
            "came".into(),
            (*pad).into(),
            (*kind).into(),
            name.as_str().into(),
            (*can_rumble).into(),
        ]),
        PadNews::Gone(pad) => list(["gone".into(), (*pad).into()]),
        PadNews::Down(pad, button) => list(["down".into(), (*pad).into(), (*button).into()]),
        PadNews::Up(pad, button) => list(["up".into(), (*pad).into(), (*button).into()]),
        PadNews::Unsupported => list(["unsupported".into()]),
        PadNews::Refused => list(["refused".into()]),
    }
}

fn read_pad(json: &Json) -> Option<PadNews> {
    let (kind, rest) = json.as_arr()?.split_first()?;
    let number = |at: usize| i32::try_from(rest.get(at)?.as_i64()?).ok();
    Some(match kind.as_str()? {
        "came" => PadNews::Came {
            pad: number(0)?,
            kind: number(1)?,
            name: string(rest.get(2)?)?,
            can_rumble: rest.get(3)?.as_bool()?,
        },
        "gone" => PadNews::Gone(number(0)?),
        "down" => PadNews::Down(number(0)?, number(1)?),
        "up" => PadNews::Up(number(0)?, number(1)?),
        "unsupported" => PadNews::Unsupported,
        "refused" => PadNews::Refused,
        _ => return None,
    })
}

fn read_socket(json: &Json) -> Option<SocketNews> {
    let (kind, rest) = json.as_arr()?.split_first()?;
    let number = || rest.first()?.as_i64()?.try_into().ok();
    Some(match kind.as_str()? {
        "open" => SocketNews::Open,
        "offline" => SocketNews::Offline,
        "refused" => SocketNews::Refused(number()?),
        "failed" => SocketNews::Failed(string(rest.first()?)?),
        "impossible" => SocketNews::Impossible(string(rest.first()?)?),
        "text" => SocketNews::Text(text(rest.first()?)?),
        "bytes" => SocketNews::Bytes(from_hex(rest.first()?.as_str()?)?),
        "closed" => SocketNews::Closed(number()?, string(rest.get(1)?)?),
        "done" => SocketNews::Done,
        _ => return None,
    })
}

/// What a recording has before its samples.
const WAVE_HEAD: usize = 44;

/// A recording is for others too, so it never has the text. Who replays one that was read from a file gets dots.
fn secret(told: &SecretTold) -> Json {
    match told {
        SecretTold::Done => "done".into(),
        SecretTold::Text(_) => "text".into(),
        SecretTold::Nothing => "nothing".into(),
        SecretTold::Unsupported => "unsupported".into(),
        SecretTold::Locked => "locked".into(),
        SecretTold::Refused => "refused".into(),
        SecretTold::Failed(why) => list([why.as_str().into()]),
    }
}

fn read_secret(json: &Json) -> Option<SecretTold> {
    Some(match json.as_str() {
        Some("done") => SecretTold::Done,
        Some("text") => SecretTold::Text(HIDDEN.to_owned()),
        Some("nothing") => SecretTold::Nothing,
        Some("unsupported") => SecretTold::Unsupported,
        Some("locked") => SecretTold::Locked,
        Some("refused") => SecretTold::Refused,
        Some(_) => return None,
        None => SecretTold::Failed(string(json.as_arr()?.first()?)?),
    })
}

fn answer(answer: &Answer) -> Json {
    let one = |kind: &str, value: Json| list([kind.into(), value]);
    match answer {
        Answer::Http(done) => {
            let response = |response: &HttpResponse| {
                // Text stays one that people can read.
                let (name, body): (&str, Json) = match std::str::from_utf8(&response.body) {
                    Ok(text) => ("body", text.into()),
                    Err(_) => ("bytes", hex(&response.body).into()),
                };
                obj! {
                    "status" => u32::from(response.status),
                    "headers" => pairs(&response.headers),
                    name => body,
                    "url" => &*response.url,
                }
            };
            one("http", result(done, response, http_failure))
        }
        Answer::HttpPart(done) => {
            let bytes = |bytes: &Vec<u8>| hex(bytes).into();
            one("http part", result(done, bytes, http_failure))
        }
        Answer::Bytes(done) => {
            let bytes = |bytes: &Vec<u8>| hex(bytes).into();
            one("bytes", result(done, bytes, file_failure))
        }
        Answer::Done(done) => one("done", result(done, |()| Json::Null, file_failure)),
        Answer::Entry(done) => one("entry", result(done, file_entry, file_failure)),
        Answer::Entries(done) => {
            let entries = |files: &Vec<FileEntry>| list(files.iter().map(file_entry));
            one("entries", result(done, entries, file_failure))
        }
        Answer::Files(files) => one("files", list(files.iter().map(file_entry))),
        Answer::Agreed(agreed) => one("agreed", (*agreed).into()),
        Answer::Changed => one("changed", Json::Null),
        Answer::Shared(how) => one(
            "shared",
            match how {
                Sharing::Shared => "shared",
                Sharing::Copied => "copied",
                Sharing::Cancelled => "cancelled",
            }
            .into(),
        ),
        Answer::NotAwake(why) => one(
            "not awake",
            match why {
                NotAwake::Unsupported => "unsupported",
                NotAwake::Refused => "refused",
            }
            .into(),
        ),
        Answer::Spoken(how) => one("spoken", how.name().into()),
        Answer::Scheduled(who) => one(
            "scheduled",
            match who {
                Scheduled::BySystem => "by system",
                Scheduled::WhileRunning => "while running",
                Scheduled::Refused => "refused",
            }
            .into(),
        ),
        Answer::Location(located) => one("location", self::located(*located)),
        Answer::Chosen(what) => one("chosen", what.number().into()),
        Answer::Text(text) => one("text", text.as_deref().into()),
        Answer::Socket(news) => one("socket", socket(news)),
        Answer::Tape(news) => one(
            "tape",
            list([
                (news.what as u32).into(),
                news.number.into(),
                num(news.place),
                news.text.as_str().into(),
                num(news.size.0),
                num(news.size.1),
            ]),
        ),
        Answer::Camera(sight) => one(
            "camera",
            list([
                (sight.what as u32).into(),
                num(sight.width),
                num(sight.height),
                sight.is_front.into(),
                sight.has[0].into(),
                sight.has[1].into(),
                sight.text.as_str().into(),
            ]),
        ),
        // Nobody who looks into a program sees what was there. A photo becomes a gray one of the same size.
        Answer::Photo(shot) => one(
            "photo",
            list([
                (!shot.data.is_empty()).into(),
                num(shot.width),
                num(shot.height),
                shot.text.as_str().into(),
            ]),
        ),
        Answer::Place(place) => one("place", num(*place)),
        Answer::Microphone(heard) => one(
            "microphone",
            list([
                (heard.what as u32).into(),
                num(heard.level),
                num(heard.place),
                // Nobody who looks into a program hears what was said. The file stays as long.
                hex(&heard.data[..heard.data.len().min(WAVE_HEAD)]).into(),
                (heard.data.len() as u32).into(),
                heard.text.as_str().into(),
            ]),
        ),
        Answer::Pad(news) => one("pad", pad(news)),
        Answer::Secret(told) => one("secret", secret(told)),
        Answer::Converted(made) => one("converted", result(made, converted, picture_failure)),
        Answer::Foreign(done) => one("foreign", result(done, value, trap)),
    }
}

/// A recording can come to others, so it has no place of a person. When it is played, the device is at 0° N, 0° E.
fn located(located: Located) -> Json {
    match located {
        Located::Allowed => "allowed".into(),
        Located::At(place) => obj! { "at" => num(place.at) },
        Located::Not(NoLocation::Refused) => "refused".into(),
        Located::Not(NoLocation::Unsupported) => "unsupported".into(),
        Located::Not(NoLocation::Unavailable) => "unavailable".into(),
    }
}

fn read_located(json: &Json) -> Option<Located> {
    if let Some(at) = json.get("at") {
        return Some(Located::At(Place {
            latitude: 0.0,
            longitude: 0.0,
            accuracy: 0.0,
            at: read_num(at)?,
        }));
    }
    Some(match json.as_str()? {
        "allowed" => Located::Allowed,
        "refused" => Located::Not(NoLocation::Refused),
        "unsupported" => Located::Not(NoLocation::Unsupported),
        "unavailable" => Located::Not(NoLocation::Unavailable),
        _ => return None,
    })
}

fn read_answer(json: &Json) -> Option<Answer> {
    let [kind, value] = json.as_arr()? else {
        return None;
    };
    Some(match kind.as_str()? {
        "http" => {
            let response = |json: &Json| {
                Some(HttpResponse {
                    status: json.get("status")?.as_i64()?.try_into().ok()?,
                    headers: read_pairs(json.get("headers")?)?,
                    body: match json.get("bytes") {
                        Some(bytes) => from_hex(bytes.as_str()?)?,
                        None => json.get("body")?.as_str()?.into(),
                    },
                    // What was recorded before answers had one.
                    url: json.get("url").and_then(text).unwrap_or_default(),
                    took: std::time::Duration::ZERO,
                })
            };
            Answer::Http(read_result(value, response, read_http_failure)?)
        }
        "http part" => {
            let bytes = |json: &Json| from_hex(json.as_str()?);
            Answer::HttpPart(read_result(value, bytes, read_http_failure)?)
        }
        "bytes" => {
            let bytes = |json: &Json| from_hex(json.as_str()?);
            Answer::Bytes(read_result(value, bytes, read_file_failure)?)
        }
        "done" => Answer::Done(read_result(value, |_| Some(()), read_file_failure)?),
        "entry" => Answer::Entry(read_result(value, read_file_entry, read_file_failure)?),
        "entries" => Answer::Entries(read_result(
            value,
            |files| all(files, read_file_entry),
            read_file_failure,
        )?),
        "files" => Answer::Files(all(value, read_file_entry)?),
        "agreed" => Answer::Agreed(value.as_bool()?),
        "changed" => Answer::Changed,
        "shared" => Answer::Shared(match value.as_str()? {
            "shared" => Sharing::Shared,
            "copied" => Sharing::Copied,
            "cancelled" => Sharing::Cancelled,
            _ => return None,
        }),
        "not awake" => Answer::NotAwake(match value.as_str()? {
            "unsupported" => NotAwake::Unsupported,
            "refused" => NotAwake::Refused,
            _ => return None,
        }),
        "spoken" => Answer::Spoken(Spoken::from_name(value.as_str()?)?),
        "scheduled" => Answer::Scheduled(match value.as_str()? {
            "by system" => Scheduled::BySystem,
            "while running" => Scheduled::WhileRunning,
            "refused" => Scheduled::Refused,
            _ => return None,
        }),
        "location" => Answer::Location(read_located(value)?),
        "chosen" => {
            let number = i32::try_from(value.as_i64()?).ok()?;
            Answer::Chosen(Chosen::from_number(number)?)
        }
        "text" => Answer::Text(text(value)),
        "socket" => Answer::Socket(read_socket(value)?),
        "tape" => match value.as_arr()? {
            [what, number, place, text, width, height] => Answer::Tape(TapeNews {
                what: *TapeWhat::ALL.get(usize::try_from(what.as_i64()?).ok()?)?,
                number: number.as_i64()?.try_into().ok()?,
                place: read_num(place)?,
                size: (read_num(width)?, read_num(height)?),
                text: string(text)?,
            }),
            _ => return None,
        },
        "camera" => match value.as_arr()? {
            [what, width, height, is_front, has_back, has_front, text] => Answer::Camera(Sight {
                what: *Seen::ALL.get(usize::try_from(what.as_i64()?).ok()?)?,
                width: read_num(width)?,
                height: read_num(height)?,
                is_front: is_front.as_bool()?,
                has: [has_back.as_bool()?, has_front.as_bool()?],
                text: string(text)?,
            }),
            _ => return None,
        },
        "photo" => match value.as_arr()? {
            [is_there, width, height, text] => {
                let (width, height) = (read_num(width)?, read_num(height)?);
                let gray = format!(
                    "<svg xmlns='http://www.w3.org/2000/svg' width='{width}' height='{height}'><rect width='100%' height='100%' fill='#808080'/></svg>"
                );
                Answer::Photo(Shot {
                    data: if is_there.as_bool()? {
                        gray.into_bytes()
                    } else {
                        Vec::new()
                    },
                    width,
                    height,
                    text: string(text)?,
                })
            }
            _ => return None,
        },
        "place" => Answer::Place(read_num(value)?),
        "microphone" => match value.as_arr()? {
            [what, level, place, head, size, text] => Answer::Microphone(Heard {
                what: *Sense::ALL.get(usize::try_from(what.as_i64()?).ok()?)?,
                level: read_num(level)?,
                place: read_num(place)?,
                data: {
                    let mut data = from_hex(head.as_str()?)?;
                    data.resize(usize::try_from(size.as_i64()?).ok()?, 0);
                    data
                },
                text: string(text)?,
            }),
            _ => return None,
        },
        "pad" => Answer::Pad(read_pad(value)?),
        "secret" => Answer::Secret(read_secret(value)?),
        "converted" => Answer::Converted(read_result(value, read_converted, read_picture_failure)?),
        "foreign" => Answer::Foreign(read_result(value, read_value, read_trap)?),
        _ => return None,
    })
}
