# The weather of a town

At the end you have a program that finds a town by its name, draws the temperatures of its next days on one scale, and remembers your favorites. Plan about an hour. It helps to know [State](../../docs/guide/03-state.md), [Values and functions](../../docs/guide/04-values.md) and [Components](../../docs/guide/05-components.md) before. For everything else there is a link where it comes up.

The weather comes from [Open-Meteo](https://open-meteo.com/), a service on the web. It is free as long as you don't earn money with it, and needs no key and no account. You ask at a web address and get text back. This tutorial is about what lies between that text and a good screen: reading it, waiting for it, and what to show when it doesn't come.

## Make up a week

Don't begin with the network. Begin with what people should see, and make up the numbers. Then you can look at your program from the first minute, also without a connection.

Make a package:

```sh
mosaic new weather
cd weather
```

Replace everything in `src/main.mos` with this:

```mosaic
//! The weather of the next days, in any town.

import std.style.{IconData}
import std.time.{Date}
import std.ui.{Base}

/// What it looks like outside.
struct Sky {
  title: string
  icon: IconData
}

/// The weather of one day, in degrees Celsius.
struct Day {
  date: Date
  sky: Sky
  low: float
  high: float
}

const made_up = [
  Day(date: Date(2026, 6, 1), sky: Sky("Clear", .sun), low: 15.6, high: 24.4),
  Day(date: Date(2026, 6, 2), sky: Sky("Cloudy", .cloud), low: 17.0, high: 26.1),
  Day(date: Date(2026, 6, 3), sky: Sky("Storm", .cloud_lightning), low: 16.2, high: 21.8),
  Day(date: Date(2026, 6, 4), sky: Sky("Rain", .cloud_rain), low: 12.9, high: 17.3),
]

export component App {
  Column(pad: space.xl, max_width: 560px) { Week(days: made_up) }
}

/// All days below each other, today first.
component Week {
  property days: List<Day>

  Column(role: .list, gap: space.md) {
    for day in days key day.date { day_row(day, is_today: day == days[0]) }
  }
}

/// A day with its lowest and its highest temperature.
func day_row(day: Day, is_today: bool) -> View =
  Row(role: .list_item, gap: space.sm, font: font.small.numeric) {
    Text(if is_today { "Today" } else { day.date.weekday.text() }, width: 88px)
    Icon(day.sky.icon, label: day.sky.title, size: 20px)
    temperature("Low", day.low)
    temperature("High", day.high)
  }

func temperature(name: string, value: float) -> View =
  Text(degrees(value), label: "$name ${degrees(value)}", width: 36px, text_align: .end)

func degrees(value: float) -> string = "${value.round()}°"
```

Start it with `mosaic run`, and leave the window open. You see four lines, each with a day, an icon and two temperatures.

- `Sky` is a [struct](../../docs/guide/04-values.md#things-of-your-own) with a word and a picture. We always need both, so they stay together.
- `Date` comes with Mosaic, and knows its weekday.
- The icon has a `label`, because it says something that no text beside it says. The temperatures have one too: on the screen is "16°", and somebody who can't see it hears "Low 16°".
- `day_row` and `temperature` have no state and no events, so a [function](../../docs/guide/05-components.md#when-a-function-is-enough) is enough. With `.numeric` and `text_align: .end`, the digits stand exactly below each other.

## Draw all days on one scale

Eight numbers have to be read one after the other. Bars can be compared with one look, if all of them share the same scale. Its left end is the lowest temperature of the whole week, its right end the highest. A bar further to the right is a warmer day, and a long bar is a day with a cold morning and a warm afternoon.

Replace `Week` and `day_row`:

```mos
/// Today in large, and all days on one scale.
component Week {
  property days: List<Day>
  computed today = days[0]
  computed lowest = days.map(day => day.low).min()
  computed highest = days.map(day => day.high).max()

  /// Where a temperature lies between the lowest and the highest one.
  func part(value: float) -> Ratio = 1x * ((value - lowest) / max(highest - lowest, 1.0))

  Column(gap: space.xl) {
    Row(gap: space.lg) {
      Icon(today.sky.icon, size: 48px)
      Text(degrees(today.high), font: font.display.numeric)
      Text("${today.sky.title}, down to ${degrees(today.low)}", fill: true, color: color.text_muted)
    }
    Column(role: .list, gap: space.md) {
      for day in days key day.date {
        day_row(day, is_today: day == today, start: part(day.low), end: part(day.high))
      }
    }
  }
}

/// A day, and a bar that begins and ends where its temperatures lie on the scale.
func day_row(day: Day, is_today: bool, start: Ratio, end: Ratio) -> View =
  Row(role: .list_item, gap: space.sm, font: font.small.numeric) {
    Text(if is_today { "Today" } else { day.date.weekday.text() }, width: 88px)
    Icon(day.sky.icon, label: day.sky.title, size: 20px)
    temperature("Low", day.low)
    Row(fill: true, hidden: true, height: 6px, radius: radius.full, background: color.surface_sunken) {
      Box(fill: 1fr * start)
      Box(fill: 1fr * (end - start), height: 6px, radius: radius.full, background: color.data_1)
      Box(fill: 1fr * (100% - end))
    }
    temperature("High", day.high)
  }
```

- `part` says where a temperature lies on the scale, from 0% to 100%. In our week, the lowest one is 12.9 and the highest 26.1. The first day goes from 15.6 to 24.4, so its bar begins at 20% and ends at 87%.
- `max(highest - lowest, 1.0)` keeps us from dividing by zero when all temperatures are the same.
- The scale belongs to `Week`, since only `Week` knows all days. A row gets two finished shares.
- The bar is a `Row` with three boxes. `fill` takes a share of the free space, so the first box is the empty part before, the second the colored one, and the third the rest. No pixels are counted, and it fits into any width. [Layout](../../docs/guide/07-layout.md) says more about `fill`.
- The bar repeats what the numbers say. With `hidden: true`, programs that read the screen aloud leave it out.

Above the list, the highest temperature of today now stands in the largest font, since it is what most people come for.

## Read what the service sends

Before we ask, we should know what the answer looks like. Open-Meteo sends a text in JSON. This is one, shortened to two days:

```json
{
  "timezone": "Europe/Lisbon",
  "daily": {
    "time": ["2026-06-01", "2026-06-02"],
    "weather_code": [0, 61],
    "temperature_2m_min": [15.6, 17.0],
    "temperature_2m_max": [24.4, 21.2]
  }
}
```

There are no days in it, but four lists. The first entry of each belongs to the first day. The weather is a number from a list of the World Meteorological Organization: 0 is a clear sky, 61 is rain. We want days with a sky. So we make a second file, `src/open_meteo.mos`, that knows both forms and turns one into the other.

Move `Sky` and `Day` there, and write `export` in front of both. `Sky` gets a function that knows the numbers. Put it below `icon`:

```mos
  /// What a number in the list of the World Meteorological Organization stands for.
  static func of(code: int) -> Sky = match code {
    case 0 | 1 => Sky("Clear", .sun)
    case 2 | 3 => Sky("Cloudy", .cloud)
    case 45 | 48 => Sky("Fog", .cloud_fog)
    case 51..67 | 80..82 => Sky("Rain", .cloud_rain)
    case 71..77 | 85 | 86 => Sky("Snow", .cloud_snow)
    case 95..99 => Sky("Storm", .cloud_lightning)
    case _ => Sky("Unknown", .circle_question_mark)
  }
```

Below them, describe the answer:

```mos
struct ForecastAnswer { daily: Daily }

/// One list for each fact. The same position in all of them is the same day.
struct Daily {
  time: List<string>
  weather_code: List<int?>
  temperature_2m_min: List<float?>
  temperature_2m_max: List<float?>

  func days() -> List<Day> = time.indices.compact_map(i => day(i))

  /// The day at a position, or `none` if a part of it is missing.
  func day(i: int) -> Day? = Day(
    date: Date.parse(time[i])?,
    sky: Sky.of((weather_code.get(i)?)?),
    low: (temperature_2m_min.get(i)?)?,
    high: (temperature_2m_max.get(i)?)?,
  )
}
```

In `src/main.mos`, one line at the top takes the place of what has moved:

```mos
import open_meteo.{Day, Sky}
```

- The names in `Daily` are those in the text, letter by letter. What the text has in addition, like `timezone`, is ignored.
- `List<float?>` is a list with gaps. When the service doesn't know a value, it can send `null`, and `null` becomes `none`.
- `day` puts one day together. Each `?` means: if there is nothing here, the whole day is `none`. In `(temperature_2m_min.get(i)?)?` there are two, because there are two questions. Is the list long enough? And is there a value at this position?
- `compact_map` asks for the day at each position, and leaves out the ones that are `none`.

On the screen, nothing has changed. `mosaic check` tells you whether the two files fit together. The rest of the program will never see a list named `temperature_2m_max`. If you take another service one day, only this file has to change.

## Ask for the next days

Now both ends exist, and we connect them. Two functions go into `src/open_meteo.mos`, and a `Place` that says where to look. In `src/main.mos`, the made-up week gives way to a component `Forecast`. This is the whole program so far:

```toml mosaic.toml
name = "weather"
version = "0.1.0"
edition = "2027"
```

```mosaic src/open_meteo.mos
//! What Open-Meteo knows about places and their weather, and how to ask it.

import std.http.{HttpError}
import std.json
import std.style.{IconData}
import std.time.{Date}

/// A town, or anything else on the map that has a name.
export struct Place {
  name: string
  latitude: float
  longitude: float
}

/// What it looks like outside.
export struct Sky {
  title: string
  icon: IconData

  /// What a number in the list of the World Meteorological Organization stands for.
  static func of(code: int) -> Sky = match code {
    case 0 | 1 => Sky("Clear", .sun)
    case 2 | 3 => Sky("Cloudy", .cloud)
    case 45 | 48 => Sky("Fog", .cloud_fog)
    case 51..67 | 80..82 => Sky("Rain", .cloud_rain)
    case 71..77 | 85 | 86 => Sky("Snow", .cloud_snow)
    case 95..99 => Sky("Storm", .cloud_lightning)
    case _ => Sky("Unknown", .circle_question_mark)
  }
}

/// The weather of one day, in degrees Celsius.
export struct Day {
  date: Date
  sky: Sky
  low: float
  high: float
}

struct ForecastAnswer { daily: Daily }

/// One list for each fact. The same position in all of them is the same day.
struct Daily {
  time: List<string>
  weather_code: List<int?>
  temperature_2m_min: List<float?>
  temperature_2m_max: List<float?>

  func days() -> List<Day> = time.indices.compact_map(i => day(i))

  /// The day at a position, or `none` if a part of it is missing.
  func day(i: int) -> Day? = Day(
    date: Date.parse(time[i])?,
    sky: Sky.of((weather_code.get(i)?)?),
    low: (temperature_2m_min.get(i)?)?,
    high: (temperature_2m_max.get(i)?)?,
  )
}

/// The next days, today first.
export async func load_days(place: Place) -> Result<List<Day>, HttpError> needs { http } {
  let position = "latitude=${place.latitude}&longitude=${place.longitude}"
  let facts = "weather_code,temperature_2m_min,temperature_2m_max"
  let url = "https://api.open-meteo.com/v1/forecast?$position&daily=$facts&timezone=auto"
  let answer = await ask<ForecastAnswer>(url)?
  return .ok(answer.daily.days())
}

/// Reads what is at an address as a `T`.
async func ask<T: Codable>(url: string) -> Result<T, HttpError> needs { http } {
  let answer = await http.get(url)?
  return json.decode<T>(answer.text).map_error(e => .failed(e.message))
}
```

```mosaic src/main.mos
//! The weather of the next days, in any town.

import open_meteo.{Day, Place, load_days}
import std.ui.{Heading, Link, Skeleton}

const lisbon = Place(name: "Lisbon", latitude: 38.72, longitude: -9.14)

export component App {
  Column(pad: space.xl, max_width: 560px) { Forecast(place: lisbon) }
}

/// A place with its next days.
component Forecast {
  property place: Place
  consume http
  async computed week = load_days(place)

  Column(gap: space.xl) {
    Heading(place.name, level: 1)
    match week {
      case loading => Skeleton(rows: 7, row_height: 32px)
      case failed(e) => Text(e.message)
      case ready(days) => Week(days: days)
    }
    Link(
      "Weather data by Open-Meteo.com",
      href: "https://open-meteo.com",
      font: font.small,
      align_self: .start,
    )
  }
}

/// Today in large, and all days on one scale.
component Week {
  property days: List<Day>
  computed today = days[0]
  computed lowest = days.map(day => day.low).min()
  computed highest = days.map(day => day.high).max()

  /// Where a temperature lies between the lowest and the highest one.
  func part(value: float) -> Ratio = 1x * ((value - lowest) / max(highest - lowest, 1.0))

  Column(gap: space.xl) {
    Row(gap: space.lg) {
      Icon(today.sky.icon, size: 48px)
      Text(degrees(today.high), font: font.display.numeric)
      Text("${today.sky.title}, down to ${degrees(today.low)}", fill: true, color: color.text_muted)
    }
    Column(role: .list, gap: space.md) {
      for day in days key day.date {
        day_row(day, is_today: day == today, start: part(day.low), end: part(day.high))
      }
    }
  }
}

/// A day, and a bar that begins and ends where its temperatures lie on the scale.
func day_row(day: Day, is_today: bool, start: Ratio, end: Ratio) -> View =
  Row(role: .list_item, gap: space.sm, font: font.small.numeric) {
    Text(if is_today { "Today" } else { day.date.weekday.text() }, width: 88px)
    Icon(day.sky.icon, label: day.sky.title, size: 20px)
    temperature("Low", day.low)
    Row(fill: true, hidden: true, height: 6px, radius: radius.full, background: color.surface_sunken) {
      Box(fill: 1fr * start)
      Box(fill: 1fr * (end - start), height: 6px, radius: radius.full, background: color.data_1)
      Box(fill: 1fr * (100% - end))
    }
    temperature("High", day.high)
  }

func temperature(name: string, value: float) -> View =
  Text(degrees(value), label: "$name ${degrees(value)}", width: 36px, text_align: .end)

func degrees(value: float) -> string = "${value.round()}°"
```

First you see gray bars, and then the next seven days in Lisbon.

- `ask` gets an address and reads the answer as whatever type you want. `<T: Codable>` means: any type `T` that can be read from JSON. The search for a town will use it too, with another type.
- `await` waits without stopping the program, and the `?` behind it hands a failure on to whoever has called. `needs { http }` says that the function uses the network. [Time and network](../../docs/guide/11-async.md) explains all three.
- `timezone=auto` asks for days that begin at midnight in that place. So the first day is today there, wherever you are.
- `async computed week` runs `load_days`, and runs it again when `place` changes. It is `loading`, `failed` or `ready`, and `match` doesn't let you forget one of them.
- The `Skeleton` has seven lines, about as high as the week that takes its place. So the link below hardly moves when the answer comes.
- That link is a condition of Open-Meteo: whoever shows its data says where they come from.

## Let it fail

Switch off your network, and start the program again. It says "No internet connection", and that is the end. Even when the connection is back, only a new start helps. Three things can go wrong, and each needs something else.

**No answer comes.** Then it helps to try again, later. `ErrorNote` shows the message with a button for this. In `Forecast`, change one line:

```mos
      case failed(e) => ErrorNote(message: e.message, on retry => week.reload())
```

The `import` at the top needs `ErrorNote` too. The editor or `mosaic fix` writes that for you, here and for every new name of the library in the next steps.

**The answer can't be read.** Perhaps the service has changed its form. The message of `json.decode` helps you to correct the program, but nobody else can do anything with it. So `ask` says it in other words:

```mos
/// Reads what is at an address as a `T`.
async func ask<T: Codable>(url: string) -> Result<T, HttpError> needs { http } {
  let answer = await http.get(url)?
  return json.decode<T>(answer.text).map_error(_ => .failed("The weather service sent something unreadable"))
}
```

**There are no days in the answer.** This one is easy to miss. `Week` takes `days[0]`, and if there is no first day, the program stops. An empty week is of no use to anybody, so `load_days` treats it as a failure:

```mos
/// The next days, today first. There is always at least one.
export async func load_days(place: Place) -> Result<List<Day>, HttpError> needs { http } {
  let position = "latitude=${place.latitude}&longitude=${place.longitude}"
  let facts = "weather_code,temperature_2m_min,temperature_2m_max"
  let url = "https://api.open-meteo.com/v1/forecast?$position&daily=$facts&timezone=auto"
  let answer = await ask<ForecastAnswer>(url)?
  let days = answer.daily.days()
  return if days.is_empty { .error(.failed("No forecast for this place")) } else { .ok(days) }
}
```

Now `Week` can rely on it, and doesn't have to ask.

Try it: start without a network, switch the network on, press "Try again". `week.reload()` starts the same function once more. In the meantime the gray bars are back, so everybody sees that something happens.

## Search for a town

So far, the town is always Lisbon. Open-Meteo has a second address that finds places by their name. Its answer has a list `results`. A place needs more than before, since there is a Lisbon in Portugal and several in the United States. In `src/open_meteo.mos`, replace `Place`, and add the rest:

```mos
/// A town, or anything else on the map that has a name.
export struct Place {
  id: int
  name: string
  latitude: float
  longitude: float
  country: string = ""
  /// The largest part of the country that it lies in, such as a state.
  admin1: string = ""

  /// Where it is, to tell places with the same name apart.
  computed region: string = [admin1, country].filter(part => part != "").join(", ")
}

/// `results` is left out by the service when nothing fits.
struct PlacesAnswer { results: List<Place> = [] }

/// Up to five places with this name. It waits a moment first, so that the next letter can stop it.
export async func find_places(name: string) -> Result<List<Place>, HttpError> needs { clock, http } {
  if name.count < 2 { return .ok([]) }
  await clock.sleep(300ms)
  let address = "https://geocoding-api.open-meteo.com/v1/search?name=${url.encode(name)}&count=5"
  let answer = await ask<PlacesAnswer>(address)?
  return .ok(answer.results)
}
```

- When nothing is found, the service doesn't send an empty list, it sends no `results` at all. A field with a default may be missing. So the default `[]` is right here, and `""` for a place without a country.
- `find_places` begins with a pause. An `async computed` will call it for each letter that somebody types, and ends the call before. So most calls end during their pause, and only the last one reaches the service.
- `url.encode` is for names like "São Paulo". In an address, a space or an `&` has a meaning of its own. So everything but simple letters and digits is written as `%` and two digits, and `São` becomes `S%C3%A3o`.

The field and its results are a component of their own, in `src/main.mos`:

```mos
/// A field for a name, and the places that have it.
component PlaceSearch {
  event choose(place: Place)
  consume clock, http
  state query = ""
  async computed found = find_places(query.trim())

  func take(place: Place) {
    query = ""
    choose(place)
  }
  func take_first() {
    if let .ready(places) = found, let first = places.first { take(first) }
  }

  Column(gap: space.md) {
    SearchField(label: "Search for a town", value: bind query, on submit => take_first())
    if query.trim().count >= 2 {
      match found {
        case loading => Skeleton(rows: 3, row_height: 36px)
        case failed(e) => ErrorNote(message: e.message, on retry => found.reload())
        case ready(places) => Column(gap: space.xs) {
          if places.is_empty { Text("No place has this name.", live: .polite) }
          for place in places key place.id {
            Button(on click => take(place)) {
              Text(place.name, overflow: .ellipsis)
              Text(place.region, fill: true, color: color.text_muted, overflow: .ellipsis)
            }
          }
        }
      }
    }
  }
}
```

It shows the same cases as before, and one more: a name that no place has. The component doesn't know what happens with a choice. It sends the event `choose`, and clears the field. Enter takes the first result, but only when the answer is there: `if let .ready(places) = found` says exactly that.

`App` remembers which place is shown. In the beginning there is none, and it says what to do:

```mos
export component App {
  state shown: Place? = none

  Scroll(width: .fill, height: .fill) {
    Column(width: .fill, max_width: 560px, align_self: .center, pad: space.xl, gap: space.xl) {
      PlaceSearch(on choose(place) => shown = place)
      if let place = shown {
        Forecast(place: place)
      } else {
        EmptyState(title: "Which town?", text: "Search for one to see its next days.", icon: .map_pin)
      }
    }
  }
}
```

`Scroll` lets people reach the last day in a small window. With `max_width`, a name and its temperatures stay close in a wide one.

Add `find_places` to the `import`, and remove `lisbon`. In `Forecast`, show below the name which Lisbon it is:

```mos
    Column {
      Heading(place.name, level: 1)
      Text(place.region, color: color.text_muted)
    }
```

Type "lisbon". A moment after the last letter, up to five places appear. Choose one, and its days appear below. If you choose a second town while the first is still loading, the first answer is dropped. The name and the days always belong together.

> **Why not `week.value`?** It keeps the last result while something new is loading, which is often nice. Here it would show the days of the old town below the name of the new one.

## Keep your favorites

Nobody wants to search for their own town every morning. The favorites belong to the whole program and have to survive its end, so they live in a [service](../../docs/guide/10-shared-state.md) of our own:

```mos
/// Places that somebody wants to see again, kept on this device.
service favorites {
  consume storage
  state places: List<Place> = json.decode<List<Place>>(storage.get("favorites") ?? "[]").or([])

  func has(place: Place) -> bool = places.any(other => other.id == place.id)

  /// Adds the place, or takes it away if it is there.
  func toggle(place: Place) {
    places = if has(place) { places.filter(other => other.id != place.id) } else { places.concat([place]) }
  }

  watch places { storage.set("favorites", json.encode(places)) }
}
```

`Place` is made of numbers and texts, so `json.encode` can write it without help. Others can read the list, but only `toggle` changes it, and `watch` keeps it after each change.

`App` begins with the first favorite, and has a button for each of them:

```mos
export component App {
  consume favorites
  state shown: Place? = favorites.places.first

  Scroll(width: .fill, height: .fill) {
    Column(width: .fill, max_width: 560px, align_self: .center, pad: space.xl, gap: space.xl) {
      PlaceSearch(on choose(place) => shown = place)
      if !favorites.places.is_empty {
        Flow(gap: space.sm, role: .group, label: "Favorites") {
          for place in favorites.places key place.id {
            Button(use Small, on click => shown = place) { Text(place.name, overflow: .ellipsis) }
          }
        }
      }
      if let place = shown {
        Forecast(place: place)
      } else {
        EmptyState(title: "Which town?", text: "Search for one to see its next days.", icon: .map_pin)
      }
    }
  }
}
```

`shown` is a `state`, and `favorites.places.first` is only its first value. If it were `computed`, another town would jump onto the screen in the moment in which you take the star away from this one.

The star is in `Forecast`, beside the name:

```mos
/// A place with its next days.
component Forecast {
  property place: Place
  consume favorites, http
  async computed week = load_days(place)
  computed is_favorite = favorites.has(place)

  Column(gap: space.xl) {
    Row(gap: space.md, align: .start) {
      Column(fill: true, min_width: 0px) {
        Heading(place.name, level: 1)
        Text(place.region, color: color.text_muted)
      }
      IconButton(
        icon: .star,
        label: if is_favorite { "Remove from favorites" } else { "Add to favorites" },
        active: is_favorite,
        on click => favorites.toggle(place),
      )
    }
    match week {
      case loading => Skeleton(rows: 7, row_height: 32px)
      case failed(e) => ErrorNote(message: e.message, on retry => week.reload())
      case ready(days) => Week(days: days)
    }
    Link("Weather data by Open-Meteo.com", href: "https://open-meteo.com", font: font.small, align_self: .start)
  }
}
```

- The button says what it will do, "Add to favorites" or "Remove from favorites", and not only that it is a star.
- A column never gets narrower than its longest word, so a town like Thiruvananthapuram would push the star out of a narrow window. With `min_width: 0px`, the word breaks instead.

Add two towns, close the program, and start it again: the first of them is there.

## Test it without the network

You don't want to switch off your network, or wait for a pause, each time you change a line. In a test, something else can stand in the place of the network and of the clock. Add this at the end of `src/main.mos`:

```mos
const lisbon = Place(id: 2267057, name: "Lisbon", latitude: 38.72, longitude: -9.14, country: "Portugal")

const forecast = """
  {"daily": {"time": ["2026-06-01", "2026-06-02"], "weather_code": [0, 61],
    "temperature_2m_min": [15.6, 17.0], "temperature_2m_max": [24.4, 21.2]}}
  """

/// Answers like Open-Meteo, as long as there is a connection.
service FakeWeather for http {
  state is_offline = false
  func set_offline(value: bool) { is_offline = value }

  async func send(request: Request) -> Result<Response, HttpError> {
    if is_offline { return .error(.offline) }
    let body = if request.url.contains("/search") { json.encode(["results": [lisbon]]) } else { forecast }
    return .ok(Response(status: 200, body: .text(body)))
  }
}

test "finds a town and shows its days" {
  let clock = TestClock()
  let view = render App() with { clock, http: FakeWeather() }
  view.find(.search_field, "Search for a town").type("Lisbon")
  clock.advance(300ms)
  view.find(.button, "Lisbon Portugal").click()
  expect view.has(.heading, "Lisbon")
  expect view.text.contains("Clear, down to 16°")
  expect view.text.contains("Tuesday")
}

test "tries again when the connection is back" {
  let http = FakeWeather()
  http.set_offline(true)
  let view = render Forecast(place: lisbon) with { http }
  expect view.text.contains("No internet connection")
  http.set_offline(false)
  view.find(.button, "Try again").click()
  expect view.text.contains("Clear, down to 16°")
}

test "begins with the first favorite" {
  storage.set("favorites", json.encode([lisbon]))
  let view = render App() with { http: FakeWeather() }
  expect view.has(.heading, "Lisbon")
  view.find(.button, "Remove from favorites").click()
  expect storage.get("favorites") == "[]"
}
```

```sh
mosaic test
```

- `FakeWeather` is an `http` with answers of its own. It sends text, as the service does, so the tests also go through `ask`, `Daily` and `Sky.of`.
- `clock.advance(300ms)` lets exactly the pause pass. No test waits for real.
- The second test does what you did by hand: no network, then a network, then "Try again".
- Storage is empty at the beginning of each test. The third one puts a favorite there, as if the program had run yesterday.

These tests can't tell you whether Open-Meteo still answers in this form. But you know what people see if it doesn't: a message that they understand. [Tests](../../docs/guide/14-tests.md) has more about all of this.

## Give it its colors

The program still has the colors that every program begins with. Cool grays and a warm orange fit the weather better. A [theme](../../docs/guide/08-look.md) needs four numbers for that, and `app` gives the window its name and size. Put both below the `import`:

```mos
theme Outdoors {
  look { hue = 235.0, accent_hue = 45.0, tint = 1.5, roundness = 1.4 }
}

app Weather {
  theme = Outdoors
  window Main(title: "Weather", width: 560px, height: 720px, min_width: 320px) { App() }
}
```

We have never written a color, only names such as `color.data_1` and `color.text_muted`. So the bars, the star and the grays all follow, in the light and in the dark.

This is the finished program:

```toml mosaic.toml
name = "weather"
version = "0.1.0"
edition = "2027"
```

```mosaic src/open_meteo.mos
//! What Open-Meteo knows about places and their weather, and how to ask it.

import std.http.{HttpError}
import std.json
import std.style.{IconData}
import std.time.{Date}
import std.url

/// A town, or anything else on the map that has a name.
export struct Place {
  id: int
  name: string
  latitude: float
  longitude: float
  country: string = ""
  /// The largest part of the country that it lies in, such as a state.
  admin1: string = ""

  /// Where it is, to tell places with the same name apart.
  computed region: string = [admin1, country].filter(part => part != "").join(", ")
}

/// What it looks like outside.
export struct Sky {
  title: string
  icon: IconData

  /// What a number in the list of the World Meteorological Organization stands for.
  static func of(code: int) -> Sky = match code {
    case 0 | 1 => Sky("Clear", .sun)
    case 2 | 3 => Sky("Cloudy", .cloud)
    case 45 | 48 => Sky("Fog", .cloud_fog)
    case 51..67 | 80..82 => Sky("Rain", .cloud_rain)
    case 71..77 | 85 | 86 => Sky("Snow", .cloud_snow)
    case 95..99 => Sky("Storm", .cloud_lightning)
    case _ => Sky("Unknown", .circle_question_mark)
  }
}

/// The weather of one day, in degrees Celsius.
export struct Day {
  date: Date
  sky: Sky
  low: float
  high: float
}

/// `results` is left out by the service when nothing fits.
struct PlacesAnswer { results: List<Place> = [] }

struct ForecastAnswer { daily: Daily }

/// One list for each fact. The same position in all of them is the same day.
struct Daily {
  time: List<string>
  weather_code: List<int?>
  temperature_2m_min: List<float?>
  temperature_2m_max: List<float?>

  func days() -> List<Day> = time.indices.compact_map(i => day(i))

  /// The day at a position, or `none` if a part of it is missing.
  func day(i: int) -> Day? = Day(
    date: Date.parse(time[i])?,
    sky: Sky.of((weather_code.get(i)?)?),
    low: (temperature_2m_min.get(i)?)?,
    high: (temperature_2m_max.get(i)?)?,
  )
}

/// Up to five places with this name. It waits a moment first, so that the next letter can stop it.
export async func find_places(name: string) -> Result<List<Place>, HttpError> needs { clock, http } {
  if name.count < 2 { return .ok([]) }
  await clock.sleep(300ms)
  let address = "https://geocoding-api.open-meteo.com/v1/search?name=${url.encode(name)}&count=5"
  let answer = await ask<PlacesAnswer>(address)?
  return .ok(answer.results)
}

/// The next days, today first. There is always at least one.
export async func load_days(place: Place) -> Result<List<Day>, HttpError> needs { http } {
  let position = "latitude=${place.latitude}&longitude=${place.longitude}"
  let facts = "weather_code,temperature_2m_min,temperature_2m_max"
  let url = "https://api.open-meteo.com/v1/forecast?$position&daily=$facts&timezone=auto"
  let answer = await ask<ForecastAnswer>(url)?
  let days = answer.daily.days()
  return if days.is_empty { .error(.failed("No forecast for this place")) } else { .ok(days) }
}

/// Reads what is at an address as a `T`.
async func ask<T: Codable>(url: string) -> Result<T, HttpError> needs { http } {
  let answer = await http.get(url)?
  return json.decode<T>(answer.text).map_error(_ => .failed("The weather service sent something unreadable"))
}
```

```mosaic src/main.mos
//! The weather of the next days, in any town.

import open_meteo.{Day, Place, find_places, load_days}
import std.http.{HttpError, Request, Response}
import std.json
import std.test.{TestClock}
import std.ui.{Base, Button, EmptyState, ErrorNote, Heading, IconButton, Link, SearchField, Skeleton}

theme Outdoors: Base {
  look { hue = 235.0, accent_hue = 45.0, tint = 1.5, roundness = 1.4 }
}

app Weather {
  theme = Outdoors
  window Main(title: "Weather", width: 560px, height: 720px, min_width: 320px) { App() }
}

/// Places that somebody wants to see again, kept on this device.
service favorites {
  consume storage
  state places: List<Place> = json.decode<List<Place>>(storage.get("favorites") ?? "[]").or([])

  func has(place: Place) -> bool = places.any(other => other.id == place.id)

  /// Adds the place, or takes it away if it is there.
  func toggle(place: Place) {
    places = if has(place) { places.filter(other => other.id != place.id) } else { places.concat([place]) }
  }

  watch places { storage.set("favorites", json.encode(places)) }
}

export component App {
  consume favorites
  state shown: Place? = favorites.places.first

  Scroll(width: .fill, height: .fill) {
    Column(width: .fill, max_width: 560px, align_self: .center, pad: space.xl, gap: space.xl) {
      PlaceSearch(on choose(place) => shown = place)
      if !favorites.places.is_empty {
        Flow(gap: space.sm, role: .group, label: "Favorites") {
          for place in favorites.places key place.id {
            Button(use Small, on click => shown = place) { Text(place.name, overflow: .ellipsis) }
          }
        }
      }
      if let place = shown {
        Forecast(place: place)
      } else {
        EmptyState(title: "Which town?", text: "Search for one to see its next days.", icon: .map_pin)
      }
    }
  }
}

/// A field for a name, and the places that have it.
component PlaceSearch {
  event choose(place: Place)
  consume clock, http
  state query = ""
  async computed found = find_places(query.trim())

  func take(place: Place) {
    query = ""
    choose(place)
  }
  func take_first() {
    if let .ready(places) = found, let first = places.first { take(first) }
  }

  Column(gap: space.md) {
    SearchField(label: "Search for a town", value: bind query, on submit => take_first())
    if query.trim().count >= 2 {
      match found {
        case loading => Skeleton(rows: 3, row_height: 36px)
        case failed(e) => ErrorNote(message: e.message, on retry => found.reload())
        case ready(places) => Column(gap: space.xs) {
          if places.is_empty { Text("No place has this name.", live: .polite) }
          for place in places key place.id {
            Button(on click => take(place)) {
              Text(place.name, overflow: .ellipsis)
              Text(place.region, fill: true, color: color.text_muted, overflow: .ellipsis)
            }
          }
        }
      }
    }
  }
}

/// A place with its next days.
component Forecast {
  property place: Place
  consume favorites, http
  async computed week = load_days(place)
  computed is_favorite = favorites.has(place)

  Column(gap: space.xl) {
    Row(gap: space.md, align: .start) {
      Column(fill: true, min_width: 0px) {
        Heading(place.name, level: 1)
        Text(place.region, color: color.text_muted)
      }
      IconButton(
        icon: .star,
        label: if is_favorite { "Remove from favorites" } else { "Add to favorites" },
        active: is_favorite,
        on click => favorites.toggle(place),
      )
    }
    match week {
      case loading => Skeleton(rows: 7, row_height: 32px)
      case failed(e) => ErrorNote(message: e.message, on retry => week.reload())
      case ready(days) => Week(days: days)
    }
    Link(
      "Weather data by Open-Meteo.com",
      href: "https://open-meteo.com",
      font: font.small,
      align_self: .start,
    )
  }
}

/// Today in large, and all days on one scale.
component Week {
  property days: List<Day>
  computed today = days[0]
  computed lowest = days.map(day => day.low).min()
  computed highest = days.map(day => day.high).max()

  /// Where a temperature lies between the lowest and the highest one.
  func part(value: float) -> Ratio = 1x * ((value - lowest) / max(highest - lowest, 1.0))

  Column(gap: space.xl) {
    Row(gap: space.lg) {
      Icon(today.sky.icon, size: 48px)
      Text(degrees(today.high), font: font.display.numeric)
      Text("${today.sky.title}, down to ${degrees(today.low)}", fill: true, color: color.text_muted)
    }
    Column(role: .list, gap: space.md) {
      for day in days key day.date {
        day_row(day, is_today: day == today, start: part(day.low), end: part(day.high))
      }
    }
  }
}

/// A day, and a bar that begins and ends where its temperatures lie on the scale.
func day_row(day: Day, is_today: bool, start: Ratio, end: Ratio) -> View =
  Row(role: .list_item, gap: space.sm, font: font.small.numeric) {
    Text(if is_today { "Today" } else { day.date.weekday.text() }, width: 88px)
    Icon(day.sky.icon, label: day.sky.title, size: 20px)
    temperature("Low", day.low)
    Row(fill: true, hidden: true, height: 6px, radius: radius.full, background: color.surface_sunken) {
      Box(fill: 1fr * start)
      Box(fill: 1fr * (end - start), height: 6px, radius: radius.full, background: color.data_1)
      Box(fill: 1fr * (100% - end))
    }
    temperature("High", day.high)
  }

func temperature(name: string, value: float) -> View =
  Text(degrees(value), label: "$name ${degrees(value)}", width: 36px, text_align: .end)

func degrees(value: float) -> string = "${value.round()}°"

const lisbon = Place(id: 2267057, name: "Lisbon", latitude: 38.72, longitude: -9.14, country: "Portugal")

const forecast = """
  {"daily": {"time": ["2026-06-01", "2026-06-02"], "weather_code": [0, 61],
    "temperature_2m_min": [15.6, 17.0], "temperature_2m_max": [24.4, 21.2]}}
  """

/// Answers like Open-Meteo, as long as there is a connection.
service FakeWeather for http {
  state is_offline = false
  func set_offline(value: bool) { is_offline = value }

  async func send(request: Request) -> Result<Response, HttpError> {
    if is_offline { return .error(.offline) }
    let body = if request.url.contains("/search") { json.encode(["results": [lisbon]]) } else { forecast }
    return .ok(Response(status: 200, body: .text(body)))
  }
}

test "finds a town and shows its days" {
  let clock = TestClock()
  let view = render App() with { clock, http: FakeWeather() }
  view.find(.search_field, "Search for a town").type("Lisbon")
  clock.advance(300ms)
  view.find(.button, "Lisbon Portugal").click()
  expect view.has(.heading, "Lisbon")
  expect view.text.contains("Clear, down to 16°")
  expect view.text.contains("Tuesday")
}

test "tries again when the connection is back" {
  let http = FakeWeather()
  http.set_offline(true)
  let view = render Forecast(place: lisbon) with { http }
  expect view.text.contains("No internet connection")
  http.set_offline(false)
  view.find(.button, "Try again").click()
  expect view.text.contains("Clear, down to 16°")
}

test "begins with the first favorite" {
  storage.set("favorites", json.encode([lisbon]))
  let view = render App() with { http: FakeWeather() }
  expect view.has(.heading, "Lisbon")
  view.find(.button, "Remove from favorites").click()
  expect storage.get("favorites") == "[]"
}
```

## Go on

1. **The chance of rain.** Add `precipitation_probability_max` to the `facts` that you ask for. It is a list of whole numbers from 0 to 100, and may have gaps. Follow it through `Daily` and `Day` into a text in `day_row`. The answer in the tests needs it too. [Values and functions](../../docs/guide/04-values.md) helps.
2. **Results that stay while you type.** At each letter, the list gives way to gray bars. `found.value` still has the last results, and with `opacity: 60%` one sees that they aren't the newest. When there are none, the gray bars are still right. See [Time and network](../../docs/guide/11-async.md).
3. **Fahrenheit.** `Segments` lets people choose, and `&temperature_unit=fahrenheit` in the address is all that the service needs. The choice should be there at the next start, like the favorites: [Shared state](../../docs/guide/10-shared-state.md). Then no `°` says any more which one it is, so think about where to say it.
