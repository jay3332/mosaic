# The weather of a town

At the end you have a program that finds any town, draws the temperatures of its next days on one scale, and remembers your favorites. Plan about an hour. It helps to know [State](../../docs/guide/03-state.md), [Values and functions](../../docs/guide/04-values.md) and [Components](../../docs/guide/05-components.md) before. For everything else there is a link where it comes up.

The weather comes from [Open-Meteo](https://open-meteo.com/), a service in the network. It is free as long as you don't earn money with it, and needs no key and no account. You ask an address and get text back. This tutorial is about what lies between that text and a good screen: reading it, waiting for it, and what to show when it doesn't come.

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

/// What it looks like outside.
enum Sky {
  case clear
  case cloudy
  case fog
  case rain
  case snow
  case storm
  case unknown

  computed title: string = name.capitalized()
  computed icon: IconData = match self {
    case clear => .sun
    case cloudy => .cloud
    case fog => .cloud_fog
    case rain => .cloud_rain
    case snow => .cloud_snow
    case storm => .cloud_lightning
    case unknown => .circle_question_mark
  }
}

/// The weather of one day, in degrees Celsius.
struct Day {
  date: Date
  sky: Sky
  low: float
  high: float
}

const made_up = [
  Day(date: Date(2026, 6, 1), sky: .clear, low: 15.6, high: 24.4),
  Day(date: Date(2026, 6, 2), sky: .cloudy, low: 17.0, high: 26.1),
  Day(date: Date(2026, 6, 3), sky: .storm, low: 16.2, high: 21.8),
  Day(date: Date(2026, 6, 4), sky: .rain, low: 12.9, high: 17.3),
]

export component App {
  Column(pad: space.xl, max_width: 560px) { Week(days: made_up) }
}

/// All days below each other, today first.
component Week {
  property days: List<Day>

  Column(role: .list, gap: space.md) {
    for day in days key day.date { DayRow(day: day, is_today: day == days[0]) }
  }
}

/// A day with its lowest and its highest temperature.
component DayRow {
  property day: Day
  property is_today: bool

  Row(role: .list_item, gap: space.md, font: font.small.numeric) {
    Text(if is_today { "Today" } else { day.date.weekday.title }, width: 88px)
    Icon(day.sky.icon, label: day.sky.title, size: 20px)
    temperature("Low", day.low)
    temperature("High", day.high)
  }
}

func temperature(name: string, value: float) -> View =
  Text(degrees(value), label: "$name ${degrees(value)}", width: 36px, text_align: .end)

func degrees(value: float) -> string = "${value.round()}°"
```

Start it with `mosaic run`, and leave the window open. You see four lines. Each has a day, an icon and two temperatures.

- `Sky` is an [enum](../../docs/guide/04-values.md#things-of-your-own): the few kinds of weather that we want to tell apart. Every case has a `name`, so `.fog` gives the title "Fog" without another list.
- `Date` comes with Mosaic, and knows its weekday.
- The icon has a `label`, because it says something that no text beside it says. The temperatures have one too: on the screen is "16°", and somebody who can't see it hears "Low 16°".
- `temperature` has no state and no events, so a [function](../../docs/guide/05-components.md#when-a-function-is-enough) is enough. With `.numeric` and `text_align: .end`, the digits stand exactly below each other.

## Draw all days on one scale

Eight numbers have to be read one after the other. Bars can be compared with one look, if all of them share the same scale. Its left end is the lowest temperature of the whole week, its right end the highest. A bar further to the right is a warmer day, and a long bar is a day with a cold morning and a warm afternoon.

Replace `Week` and `DayRow`:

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
        DayRow(day: day, is_today: day == today, start: part(day.low), end: part(day.high))
      }
    }
  }
}

/// A day, and a bar from its lowest to its highest temperature.
component DayRow {
  property day: Day
  property is_today: bool
  /// Where the bar begins and ends.
  property start: Ratio
  property end: Ratio

  Row(role: .list_item, gap: space.md, font: font.small.numeric) {
    Text(if is_today { "Today" } else { day.date.weekday.title }, width: 88px)
    Icon(day.sky.icon, label: day.sky.title, size: 20px)
    temperature("Low", day.low)
    Row(fill: true, hidden: true, height: 6px, radius: radius.full, background: color.surface_sunken) {
      Box(fill: 1fr * start)
      Box(fill: 1fr * (end - start), height: 6px, radius: radius.full, background: color.data_1)
      Box(fill: 1fr * (100% - end))
    }
    temperature("High", day.high)
  }
}
```

- `part` says where a temperature lies on the scale, from 0% to 100%. In our week, the lowest one is 12.9 and the highest 26.1. Monday goes from 15.6 to 24.4, so its bar begins at 20% and ends at 87%.
- `max(highest - lowest, 1.0)` keeps us from dividing by zero when all days are the same.
- The scale belongs to `Week`, since only `Week` knows all days. A row gets two finished shares.
- The bar is a `Row` with three boxes. `fill` takes a share of the free space, so the first box is the empty part before, the second the colored one, and the third the rest. No pixels are counted, and it fits into any width. [Layout](../../docs/guide/07-layout.md) says more about `fill`.
- The bar repeats what the numbers say. With `hidden: true`, programs that read the screen aloud leave it out.

Above the list, the temperature of today now stands in the largest font. It is what most people come for, so they should see it first.

## Read what the service sends

Before we ask, we should know what the answer looks like. For the weather of a place, Open-Meteo sends a text in JSON. This is one, shortened to two days:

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

There are no days in it. There are four lists, and the first entry of each of them belongs to the first day. The weather is a number: 0 is a clear sky, 61 is rain. We want days with a sky. So we make a second file, `src/open_meteo.mos`, that knows both forms and turns one into the other.

Move `Sky` and `Day` there, and write `export` in front of both. `Sky` gets a function that knows the numbers. Put it above `title`:

```mos
  /// What a number of the World Meteorological Organization stands for.
  static func of(code: int) -> Sky = match code {
    case 0 | 1 => .clear
    case 2 | 3 => .cloudy
    case 45 | 48 => .fog
    case 51..67 | 80..82 => .rain
    case 71..77 | 85 | 86 => .snow
    case 95..99 => .storm
    case _ => .unknown
  }
```

Below them, describe the answer:

```mos
struct ForecastAnswer { daily: Daily }

/// One list for each fact. The same position in all of them is the same day.
struct Daily {
  time: List<string>
  weather_code: List<int>
  temperature_2m_min: List<float>
  temperature_2m_max: List<float>

  func days() -> List<Day> = time.indices.compact_map(i => day(i))

  /// The day at a position, or `none` if a part of it is missing.
  func day(i: int) -> Day? = Day(
    date: Date.parse(time[i])?,
    sky: Sky.of(weather_code.get(i)?),
    low: temperature_2m_min.get(i)?,
    high: temperature_2m_max.get(i)?,
  )
}
```

In `src/main.mos`, one line at the top takes the place of what has moved:

```mos
import open_meteo.{Day}
```

- The names in `Daily` are those in the text, letter by letter. What the text has in addition, like `timezone`, is ignored.
- `day` puts one day together. Each `?` means: if there is nothing here, the whole day is `none`. If one list is shorter than the others, a day is missing at the end, and the program goes on.
- `compact_map` asks for the day at each position, and leaves out the ones that are `none`.

On the screen, nothing has changed. The made-up week is still there, and `mosaic check` tells you whether the two files fit together. But the rest of the program will never see a list named `temperature_2m_max`. If you take another service one day, only this file has to change.

## Ask for the next days

Now both ends exist, and we connect them. Two functions go into `src/open_meteo.mos`, and a `Place` that says where to look. In `src/main.mos`, the made-up week gives way to a component `Forecast`. This is the whole program so far:

```toml mosaic.toml
name = "weather"
version = "1.0.0"
```

```mosaic src/open_meteo.mos
//! What Open-Meteo knows about places and their weather, and how to ask it.

/// A town, or anything else on the map that has a name.
export struct Place {
  name: string
  latitude: float
  longitude: float
}

/// What it looks like outside.
export enum Sky {
  case clear
  case cloudy
  case fog
  case rain
  case snow
  case storm
  case unknown

  /// What a number of the World Meteorological Organization stands for.
  static func of(code: int) -> Sky = match code {
    case 0 | 1 => .clear
    case 2 | 3 => .cloudy
    case 45 | 48 => .fog
    case 51..67 | 80..82 => .rain
    case 71..77 | 85 | 86 => .snow
    case 95..99 => .storm
    case _ => .unknown
  }

  computed title: string = name.capitalized()
  computed icon: IconData = match self {
    case clear => .sun
    case cloudy => .cloud
    case fog => .cloud_fog
    case rain => .cloud_rain
    case snow => .cloud_snow
    case storm => .cloud_lightning
    case unknown => .circle_question_mark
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
  weather_code: List<int>
  temperature_2m_min: List<float>
  temperature_2m_max: List<float>

  func days() -> List<Day> = time.indices.compact_map(i => day(i))

  /// The day at a position, or `none` if a part of it is missing.
  func day(i: int) -> Day? = Day(
    date: Date.parse(time[i])?,
    sky: Sky.of(weather_code.get(i)?),
    low: temperature_2m_min.get(i)?,
    high: temperature_2m_max.get(i)?,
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
  return json.decode<T>(answer.body).map_error(e => .failed(e.message))
}
```

```mosaic src/main.mos
//! The weather of the next days, in any town.

import open_meteo.{Day, Place, load_days}

const lisbon = Place(name: "Lisbon", latitude: 38.72, longitude: -9.14)

export component App {
  Column(pad: space.xl, max_width: 560px) { Forecast(place: lisbon) }
}

/// A place with its next days.
component Forecast {
  property place: Place
  consume http
  async computed days = load_days(place)

  Column(gap: space.xl) {
    Heading(place.name, level: 1)
    match days {
      case loading => Skeleton(rows: 7, row_height: 24px)
      case failed(e) => Text(e.message)
      case ready(days) => Week(days: days)
    }
    Link("Weather data by Open-Meteo.com", to: "https://open-meteo.com/", font: font.small)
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
        DayRow(day: day, is_today: day == today, start: part(day.low), end: part(day.high))
      }
    }
  }
}

/// A day, and a bar from its lowest to its highest temperature.
component DayRow {
  property day: Day
  property is_today: bool
  /// Where the bar begins and ends.
  property start: Ratio
  property end: Ratio

  Row(role: .list_item, gap: space.md, font: font.small.numeric) {
    Text(if is_today { "Today" } else { day.date.weekday.title }, width: 88px)
    Icon(day.sky.icon, label: day.sky.title, size: 20px)
    temperature("Low", day.low)
    Row(fill: true, hidden: true, height: 6px, radius: radius.full, background: color.surface_sunken) {
      Box(fill: 1fr * start)
      Box(fill: 1fr * (end - start), height: 6px, radius: radius.full, background: color.data_1)
      Box(fill: 1fr * (100% - end))
    }
    temperature("High", day.high)
  }
}

func temperature(name: string, value: float) -> View =
  Text(degrees(value), label: "$name ${degrees(value)}", width: 36px, text_align: .end)

func degrees(value: float) -> string = "${value.round()}°"
```

First you see gray bars, and then the next seven days in Lisbon.

- `ask` gets an address and reads the answer as whatever type you want. `<T: Codable>` means: any type `T` that can be read from JSON. We need it twice, with two types.
- `await` waits without stopping the program, and the `?` behind it hands a failure on to whoever has called. `needs { http }` says that the function uses the network. [Time and network](../../docs/guide/11-async.md) explains all three.
- `timezone=auto` asks for days that begin at midnight in that place. So the first day is today there, wherever you are.
- `async computed days` runs `load_days`, and runs it again when `place` changes. It is `loading`, `failed` or `ready`, and `match` doesn't let you forget one of them.
- The `Skeleton` has seven lines, like the list that takes its place. So the page moves very little when the answer comes.
- The link at the end is a condition of Open-Meteo: whoever shows its data says where they come from.

## Let it fail

Switch off your network, and start the program again. It says "No internet connection", and that is the end. When the connection is back, somebody has to close the program and open it again. Think of all that can go wrong, and of what helps then. There are three cases.

**No answer comes.** Then it helps to try again, later. `ErrorNote` shows the message with a button for this. In `Forecast`, change one line:

```mos
      case failed(e) => ErrorNote(message: e.message, on retry => days.reload())
```

**The answer can't be read.** Perhaps the service has changed its form. The message of `json.decode` helps you to correct the program, but nobody else can do anything with it. So `ask` says it in other words:

```mos
/// Reads what is at an address as a `T`.
async func ask<T: Codable>(url: string) -> Result<T, HttpError> needs { http } {
  let answer = await http.get(url)?
  return json.decode<T>(answer.body).map_error(_ => .failed("The weather service sent something unreadable"))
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
  if days.is_empty { return .error(.failed("No forecast for this place")) }
  return .ok(days)
}
```

Now `Week` can rely on it, and doesn't have to ask.

Try it: start without a network, switch the network on, press "Try again". `days.reload()` starts the same function once more. In the meantime the gray bars are back, so everybody sees that something happens.

## Search for a town

Lisbon is nice, but you live elsewhere. Open-Meteo has a second address that finds places by their name. Its answer has a list `results`. A place needs more than before, since there is a Lisbon in Portugal and several in the United States. In `src/open_meteo.mos`, replace `Place`, and add the rest:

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
  let url = "https://geocoding-api.open-meteo.com/v1/search?name=${escaped(name)}&count=5"
  let answer = await ask<PlacesAnswer>(url)?
  return .ok(answer.results)
}

/// The text as a part of an address, where `ã` is `%C3%A3`.
func escaped(text: string) -> string {
  let digits = "0123456789ABCDEF".chars()
  return text.to_bytes().map(byte => "%${digits[int(byte) / 16]}${digits[int(byte) % 16]}").join()
}
```

- When nothing is found, the service doesn't send an empty list, it sends no `results` at all. A field with a default may be missing. So the default `[]` is right here, and `""` for a place without a country.
- `find_places` begins with a pause. It will be called for each letter that somebody types, and each call ends the one before. While somebody types, all of them end during their pause, and only the last one reaches the service.
- `escaped` is for names like "São Paulo". In an address, a space or an `&` has a meaning of its own. So each byte of the name is written as `%` and two digits.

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
        case loading => Skeleton(rows: 3, row_height: 40px)
        case failed(e) => ErrorNote(message: e.message, on retry => found.reload())
        case ready(places) => RowList(
          items: places,
          key: place => "${place.id}",
          row: place => ListRow(
            title: place.name,
            text: place.region,
            cursor: .pointer,
            when hovered { set background = color.hover },
            on click => take(place),
          ),
          empty: Text("No place has this name.", pad: space.lg, live: .polite),
        )
      }
    }
  }
}
```

It shows the same three cases as before, and `empty` for a name that no place has. The component doesn't know what happens with a choice. It sends the event `choose`, and clears the field. For people who don't want to leave the keyboard, Enter takes the first result, but only when the answer is there: `if let .ready(places) = found` says exactly that.

`App` remembers which place is shown. In the beginning there is none, and then it says what to do:

```mos
export component App {
  state shown: Place? = none

  Scroll(width: .fill, height: .fill) {
    Column(align: .center) {
      Column(width: 100%, max_width: 560px, pad: space.xl, gap: space.xl) {
        PlaceSearch(on choose(place) => shown = place)
        if let place = shown {
          Forecast(place: place)
        } else {
          EmptyState(title: "Which town?", text: "Search for one to see its next days.", icon: .map_pin)
        }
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

> **Why not `days.value`?** It keeps the last result while something new is loading, which is often nice. Here it would show the days of the old town below the name of the new one.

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
    if has(place) {
      places.remove_where(other => other.id == place.id)
    } else {
      places.push(place)
    }
  }

  watch places { storage.set("favorites", json.encode(places)) }
}
```

`Place` is made of numbers and texts, so `json.encode` can write it without help. `toggle` is all that others can do with the list, and `watch` keeps it after each change.

`App` begins with the first favorite, and has a button for each of them:

```mos
export component App {
  consume favorites
  state shown: Place? = favorites.places.first

  Scroll(width: .fill, height: .fill) {
    Column(align: .center) {
      Column(width: 100%, max_width: 560px, pad: space.xl, gap: space.xl) {
        PlaceSearch(on choose(place) => shown = place)
        if !favorites.places.is_empty {
          Flow(gap: space.sm, role: .group, label: "Favorites") {
            for place in favorites.places key place.id {
              Button(use Small, on click => shown = place) { place.name }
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
}
```

`shown` is a `state`, and `favorites.places.first` is only its first value. If it were `computed`, another town would jump onto the screen in the moment in which you take the star away from this one.

The star is in `Forecast`, beside the name:

```mos
/// A place with its next days.
component Forecast {
  property place: Place
  consume favorites, http
  async computed days = load_days(place)
  computed is_favorite = favorites.has(place)

  Column(gap: space.xl) {
    Row(gap: space.md, align: .start) {
      Column(fill: true) {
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
    match days {
      case loading => Skeleton(rows: 7, row_height: 24px)
      case failed(e) => ErrorNote(message: e.message, on retry => days.reload())
      case ready(days) => Week(days: days)
    }
    Link("Weather data by Open-Meteo.com", to: "https://open-meteo.com/", font: font.small)
  }
}
```

The button says what it will do, "Add to favorites" or "Remove from favorites", and not only that it is a star. Add two towns, close the program, and start it again: the first of them is there.

## Test it without the network

You don't want to switch off your network each time you change a line. And you don't want to wait for a pause. In a test, something else can stand in the place of the network and of the clock. Add this at the end of `src/main.mos`:

```mos
const lisbon = Place(id: 2267057, name: "Lisbon", latitude: 38.72, longitude: -9.14, country: "Portugal")

const forecast = """
  {"daily": {
    "time": ["2026-06-01", "2026-06-02"], "weather_code": [0, 61],
    "temperature_2m_min": [15.6, 17.0], "temperature_2m_max": [24.4, 21.2]
  }}
  """

/// Answers like Open-Meteo, as long as there is a connection.
service FakeWeather for http {
  state is_offline = false
  func set_offline(value: bool) { is_offline = value }

  async func send(request: Request) -> Result<Response, HttpError> {
    if is_offline { return .error(.offline) }
    let body = if request.url.contains("/search") { json.encode(["results": [lisbon]]) } else { forecast }
    return .ok(Response(status: 200, headers: [:], body: body))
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

- `FakeWeather` is an `http` with an answer of its own. It sends text as the service does, not finished days. So the tests also go through `ask`, `Daily` and `Sky.of`.
- `clock.advance(300ms)` lets exactly the pause pass. No test waits for real.
- The second test does what you did by hand: no network, then a network, then "Try again".
- Storage is empty at the beginning of each test. The third one puts a favorite there, as if the program had run yesterday.

These tests can't tell you whether Open-Meteo still answers in this form. But you know what people see if it doesn't: a message that they understand. [Tests](../../docs/guide/14-tests.md) has more about all of this.

## Give it its colors

The program still has the colors that every program begins with. Cool grays and a warm orange fit the weather better. A [theme](../../docs/guide/08-look.md) needs four numbers for that, and `app` gives the window its name and size:

```mos
theme Outdoors {
  look { hue = 235.0  accent_hue = 45.0  tint = 1.5  roundness = 1.4 }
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
version = "1.0.0"
```

```mosaic src/open_meteo.mos
//! What Open-Meteo knows about places and their weather, and how to ask it.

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
export enum Sky {
  case clear
  case cloudy
  case fog
  case rain
  case snow
  case storm
  case unknown

  /// What a number of the World Meteorological Organization stands for.
  static func of(code: int) -> Sky = match code {
    case 0 | 1 => .clear
    case 2 | 3 => .cloudy
    case 45 | 48 => .fog
    case 51..67 | 80..82 => .rain
    case 71..77 | 85 | 86 => .snow
    case 95..99 => .storm
    case _ => .unknown
  }

  computed title: string = name.capitalized()
  computed icon: IconData = match self {
    case clear => .sun
    case cloudy => .cloud
    case fog => .cloud_fog
    case rain => .cloud_rain
    case snow => .cloud_snow
    case storm => .cloud_lightning
    case unknown => .circle_question_mark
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
  weather_code: List<int>
  temperature_2m_min: List<float>
  temperature_2m_max: List<float>

  func days() -> List<Day> = time.indices.compact_map(i => day(i))

  /// The day at a position, or `none` if a part of it is missing.
  func day(i: int) -> Day? = Day(
    date: Date.parse(time[i])?,
    sky: Sky.of(weather_code.get(i)?),
    low: temperature_2m_min.get(i)?,
    high: temperature_2m_max.get(i)?,
  )
}

/// Up to five places with this name. It waits a moment first, so that the next letter can stop it.
export async func find_places(name: string) -> Result<List<Place>, HttpError> needs { clock, http } {
  if name.count < 2 { return .ok([]) }
  await clock.sleep(300ms)
  let url = "https://geocoding-api.open-meteo.com/v1/search?name=${escaped(name)}&count=5"
  let answer = await ask<PlacesAnswer>(url)?
  return .ok(answer.results)
}

/// The next days, today first. There is always at least one.
export async func load_days(place: Place) -> Result<List<Day>, HttpError> needs { http } {
  let position = "latitude=${place.latitude}&longitude=${place.longitude}"
  let facts = "weather_code,temperature_2m_min,temperature_2m_max"
  let url = "https://api.open-meteo.com/v1/forecast?$position&daily=$facts&timezone=auto"
  let answer = await ask<ForecastAnswer>(url)?
  let days = answer.daily.days()
  if days.is_empty { return .error(.failed("No forecast for this place")) }
  return .ok(days)
}

/// Reads what is at an address as a `T`.
async func ask<T: Codable>(url: string) -> Result<T, HttpError> needs { http } {
  let answer = await http.get(url)?
  return json.decode<T>(answer.body).map_error(_ => .failed("The weather service sent something unreadable"))
}

/// The text as a part of an address, where `ã` is `%C3%A3`.
func escaped(text: string) -> string {
  let digits = "0123456789ABCDEF".chars()
  return text.to_bytes().map(byte => "%${digits[int(byte) / 16]}${digits[int(byte) % 16]}").join()
}
```

```mosaic src/main.mos
//! The weather of the next days, in any town.

import open_meteo.{Day, Place, find_places, load_days}

theme Outdoors {
  look { hue = 235.0  accent_hue = 45.0  tint = 1.5  roundness = 1.4 }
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
    if has(place) {
      places.remove_where(other => other.id == place.id)
    } else {
      places.push(place)
    }
  }

  watch places { storage.set("favorites", json.encode(places)) }
}

export component App {
  consume favorites
  state shown: Place? = favorites.places.first

  Scroll(width: .fill, height: .fill) {
    Column(align: .center) {
      Column(width: 100%, max_width: 560px, pad: space.xl, gap: space.xl) {
        PlaceSearch(on choose(place) => shown = place)
        if !favorites.places.is_empty {
          Flow(gap: space.sm, role: .group, label: "Favorites") {
            for place in favorites.places key place.id {
              Button(use Small, on click => shown = place) { place.name }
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
        case loading => Skeleton(rows: 3, row_height: 40px)
        case failed(e) => ErrorNote(message: e.message, on retry => found.reload())
        case ready(places) => RowList(
          items: places,
          key: place => "${place.id}",
          row: place => ListRow(
            title: place.name,
            text: place.region,
            cursor: .pointer,
            when hovered { set background = color.hover },
            on click => take(place),
          ),
          empty: Text("No place has this name.", pad: space.lg, live: .polite),
        )
      }
    }
  }
}

/// A place with its next days.
component Forecast {
  property place: Place
  consume favorites, http
  async computed days = load_days(place)
  computed is_favorite = favorites.has(place)

  Column(gap: space.xl) {
    Row(gap: space.md, align: .start) {
      Column(fill: true) {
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
    match days {
      case loading => Skeleton(rows: 7, row_height: 24px)
      case failed(e) => ErrorNote(message: e.message, on retry => days.reload())
      case ready(days) => Week(days: days)
    }
    Link("Weather data by Open-Meteo.com", to: "https://open-meteo.com/", font: font.small)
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
        DayRow(day: day, is_today: day == today, start: part(day.low), end: part(day.high))
      }
    }
  }
}

/// A day, and a bar from its lowest to its highest temperature.
component DayRow {
  property day: Day
  property is_today: bool
  /// Where the bar begins and ends.
  property start: Ratio
  property end: Ratio

  Row(role: .list_item, gap: space.md, font: font.small.numeric) {
    Text(if is_today { "Today" } else { day.date.weekday.title }, width: 88px)
    Icon(day.sky.icon, label: day.sky.title, size: 20px)
    temperature("Low", day.low)
    Row(fill: true, hidden: true, height: 6px, radius: radius.full, background: color.surface_sunken) {
      Box(fill: 1fr * start)
      Box(fill: 1fr * (end - start), height: 6px, radius: radius.full, background: color.data_1)
      Box(fill: 1fr * (100% - end))
    }
    temperature("High", day.high)
  }
}

func temperature(name: string, value: float) -> View =
  Text(degrees(value), label: "$name ${degrees(value)}", width: 36px, text_align: .end)

func degrees(value: float) -> string = "${value.round()}°"

const lisbon = Place(id: 2267057, name: "Lisbon", latitude: 38.72, longitude: -9.14, country: "Portugal")

const forecast = """
  {"daily": {
    "time": ["2026-06-01", "2026-06-02"], "weather_code": [0, 61],
    "temperature_2m_min": [15.6, 17.0], "temperature_2m_max": [24.4, 21.2]
  }}
  """

/// Answers like Open-Meteo, as long as there is a connection.
service FakeWeather for http {
  state is_offline = false
  func set_offline(value: bool) { is_offline = value }

  async func send(request: Request) -> Result<Response, HttpError> {
    if is_offline { return .error(.offline) }
    let body = if request.url.contains("/search") { json.encode(["results": [lisbon]]) } else { forecast }
    return .ok(Response(status: 200, headers: [:], body: body))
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

1. **The chance of rain.** Add `precipitation_probability_max` to the `facts` that you ask for. It is a list of whole numbers from 0 to 100. Follow it through `Daily` and `Day` into a text in `DayRow`. The answer in the tests needs it too. [Values and functions](../../docs/guide/04-values.md) helps.
2. **Results that stay while you type.** At each letter, the list gives way to gray bars. `found.value` still has the last results, and with `opacity: 60%` one sees that they aren't the newest. When it is empty, the gray bars are still right. See [Time and network](../../docs/guide/11-async.md).
3. **Fahrenheit.** `Segments` lets people choose, and `&temperature_unit=fahrenheit` in the address is all that the service needs. The choice should be there at the next start, like the favorites: [Shared state](../../docs/guide/10-shared-state.md). Then no `°` says any more which one it is, so think about where to say it.
