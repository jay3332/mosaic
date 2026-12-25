# Fernweh, an app for booking trips

Sign in, look at your trips, search by continent, dates and guests, choose a place and what to do there, book it and share it. The original is Flutter's own example of how an app should be built, with views, view models, use cases, repositories and services. The question of this port is what is left of these layers in Mosaic, and why. The table below answers it.

## Where it comes from

[compass_app](https://github.com/flutter/samples/tree/main/compass_app) in flutter/samples, commit `6e54d90` of 7 December 2026, written in Dart by the Flutter team. Copyright 2014 The Chromium Authors, under the BSD 3-Clause License, which is in [LICENSE](LICENSE). The license belongs to the whole repository, and there is no `NOTICE` file.

The names and texts of the places and activities are from `app/assets/destinations.json` and `activities.json` of the same repository: 17 of 137 places, and 104 of 2,723 activities. The addresses of the photographs are left out, and double spaces are single ones.

This program isn't made or approved by the authors of the original.

## Lines

| | Files | Lines | Without blank lines and comments |
| --- | --- | --- | --- |
| Original, app | 89 `.dart` files in `app/lib` | 5,801 | 4,485 |
| Original, generated | 22 files, `*.g.dart` and `*.freezed.dart` | 3,672 | 1,863 |
| Original, tests and fakes | `app/test`, `app/testing`, `app/integration_test`, `server/test` | 2,708 | 1,912 |
| Original, server | 16 files | 618 | 349 |
| Mosaic, app | 27 files, without their `test` blocks | | 2,003 |
| Mosaic, drawings of places | `landforms.mos`, `lights.mos`, `scenery.mos` | | 500 |
| Mosaic, demo server | `demo_server.mos` | | 76 |
| Mosaic, places and activities | `destination_data.mos`, `activity_data.mos` | | 129 |
| Mosaic, tests and fakes | 5 files, and the `test` blocks in the others | | 946 |

A line counts if something other than a comment stands on it. The 4,485 lines include the imports and don't include the generated files. The original's texts and its look are part of them, and its photographs come from the web. All files of `src/` together have 4,384 lines.

## Try it

There are two ways to start it, as in the original.

- `src/main.mos` needs nothing. The places lie in the app, somebody is signed in, and there is one trip.
- With `Online()` of `src/server.mos` in the place of `Router()` in `main.mos` it begins with the login, whose fields are filled in, and asks a server. `provide http = DemoHttp()` puts a server into the app that answers from the same places. Without that line it talks to `localhost:8080`, where the server of the original listens. That hasn't been tried.

## What became what

| Original | Mosaic | Why |
| --- | --- | --- |
| **View models**: seven classes, five of them `ChangeNotifier`s | Gone. `state`, `computed` and `async computed` in the component of each screen | A view model keeps state outside of a widget, because a widget is thrown away with each build, and tells the widget about changes. A component keeps its state, and what reads it follows by itself |
| What a view model decides: `valid`, `selectedContinent`, the filter by continent, the parts of the day | Pure functions and a struct: `Itinerary.can_search` and `with_guests` in `models.mos`, `on_continent` in `results.mos`, `toggled` in `activities.mos` | This is the part of a view model that is worth a test, and it needs no screen, no fake and no listener for it |
| `Command0`, `Command1` with `running`, `error`, `completed`, `clearResult`, 13 of them, and 26 lines that add and remove listeners | `async computed` for what is loaded. For what is done: an `async func`, and a `state busy` where a second press must be ignored | Loading, failing and trying again are built into `async computed`. What comes after an action stands below its `await`, so nobody has to listen for it |
| `ListenableBuilder` with `running`, `error` and `child` in five screens | `Loaded<T>` in `pieces.mos` | One component shows waiting, failing with a button, and the content |
| `Result<T>` with `Ok` and `Error`, and a `switch` after each call | `Result<T, Trouble>` of the library, and `?` | The same idea. `?` hands an error on, so `book` in `trips.mos` asks three times in three lines, and has no `switch` |
| **Repositories**: seven abstract classes, thirteen that implement them | One `service trips` without bodies, with `LocalTrips` and `ServerTrips`, and one `service session` with `LocalSession` and `ServerSession` | The one layer that had to stay: the screens mustn't know where the data comes from. Seven became two, because an app provides all of them together. In a larger app they would be split again |
| `ItineraryConfigRepository` with `get`, `set` and a `Result` for both | `service itinerary` in `itinerary.mos`, 8 lines | Several screens change it one after the other. It lies in memory and can't fail, so it is a `state` with four functions |
| **Services** `ApiClient`, `AuthApiClient`, nine functions with `try` and `finally` | `struct Ask<T>` in `api.mos`: a request and how to read its answer | Sending it is one function, `answer`. What is asked can be tested without sending anything |
| `SharedPreferencesService` | `storage` of the library | Nothing is left to wrap |
| `LocalDataService` with JSON from the assets | `local_trips.mos`, with the JSON as text in two files | Read once when it is first needed. The checker sees that the files are there, but not that they are right: a test does that |
| API models and domain models, `freezed`, `json_serializable`, 1,863 generated lines | Structs in `wire.mos` and `models.mos`, `json.decode` | Comparing, copying with changes and JSON are part of every struct. `wire.mos` has only what differs from `models.mos` |
| **Use cases** `BookingCreateUseCase`, `BookingShareUseCase` | Functions: `book` and `booking_from` in `trips.mos`, `share_text` in `booking.mos` | A class with one function and its dependencies is a function with `needs`. The rules (what is missing in an itinerary) are pure and stand apart from the asking |
| `MultiProvider`, `providersLocal`, `providersRemote`, `context.read()` | `provide` in two `app`s, `consume` where it is used | One line for each choice, without casts. A service that nobody provides is an error of the checker. In the original, the program stops when the screen opens |
| `GoRouter` with a view model made in each route, `Routes`, `int.parse` of the number | `enum Place` with `path` and `of` in `places.mos`, one `route`, and `match` in `frame.mos` | Two apps can't share routes, so they share an enum. `match` forgets no screen, and `/booking/abc` is an unknown address instead of an exception |
| `_redirect`, `refreshListenable` | `detour` in `places.mos`, `Gate` in `frame.mos` | Who may see what is a pure function with a test. `watch` leads on when somebody signs in or out |
| `AppLocalization` with a map of strings, `intl` | `struct Texts` and `context texts`, in English and German | A language that lacks a text doesn't check. The original shows `[TRYAGAIN]` then. The library's own words can't be translated, so names of months and weekdays are in there as well |
| `AppTheme`, `AppColors`, `TextStyle`s | `theme Ink`, 30 lines, and three templates in `pieces.mos` | A few numbers of `look` give all colors, light and dark. `AppColors` with its three greys isn't needed |
| `Dimens.mobile`, `Dimens.desktop` by the width of the screen | `self.width` where it matters, `Grid(columns: .fit(…))`, `Margins` | A part asks for its own width and not for that of the window |
| `Dismissible` | `gesture Push`, `leaves` and `SwipeToDelete` in `swiping.mos` | The library has nothing like it |
| `showDateRangePicker` | `DateRangePicker` in `date_picker.mos`, `Choice` in `dates.mos` | The calendar of the library knows one day. The rules of choosing are a struct with tests |
| Fakes with `requestCount`, `mockGoRouter`, `mockNetworkImages` | `service FakeTrips for trips`, `Way for router`, `Counting for http` in `fakes.mos` | A fake is an implementation like every other. The checker makes sure that it has all functions |

In short: **the boundary to the data stayed, and what stood between the data and the screens went away.** What a view model does by hand is part of the language. What is left of its logic are functions that need nothing. The interface for the data is the same idea as in the original, and it is what makes the tests, the demo and the second app possible.

The price is that nothing keeps the layers apart. A component may `consume http` and ask a server by itself. In the original the folders and constructors at least make that look wrong.

## What was left out, and what is different

Left out:

- **The name Compass, the logo, the photographs and the fonts.** This app is called Fernweh, a German word for longing to be far away. Places are drawings from their tags (`scenery.mos`), activities have icons by the words in their names, and the person has the first letter of the name. The fonts are those of the theme.
- **Most of the data**, see above. It is in English, also when the app is in German.
- **Messages for errors that can't happen here**: "Error while trying to logout", "Error while saving itinerary", "Error while saving activities" and "Error while sharing booking". These steps only change memory, or don't say that they failed.
- Most of the log. What a server refuses, or what can't be understood, is still written to it. What goes well isn't, and neither is what is missing in an itinerary.
- Dragging the row of continents with the mouse. All seven stand side by side in a wide window, and in a narrow one the wheel and the keys move them.
- `Dimens` is only "desktop" between 600 and 840 pixels in the original, and "mobile" above that. That looks like a mistake and isn't kept.

Different:

- **Deleting works without swiping.** Each trip has a button, and the Delete key works, too. Both ask first. Swiping doesn't ask, as in the original. The ground behind a row that is swiped is red instead of grey.
- **Deleting and booking go on when somebody leaves the screen.**
- **A new booking gets its own address.** The original books at `/booking` each time that address is opened, so loading the page again books again. Here `/booking` goes on to `/booking/1`. The way back leads home from there, as in the original.
- **"Back" goes one step back** on the other screens. In the original the way back of the system leads home from the search, and to the search from the results. In most cases that is the same place.
- **The calendar opens with the dates that were chosen, and closing it keeps them.** The original opens an empty one, and forgets the dates when it is closed.
- **The home screen asks for the name and the trips at the same time**, and not one after the other. "Try again" asks for both.
- **Signing out works in the app without a server, too.** In the original nothing is to be seen when the button is pressed there.
- The fields of the login have names, and its button shows that it waits.
- The other continents become darker when one is chosen, but their names stay as bright.
- No trips, no destinations, and an address that nobody knows have a screen that says so. The results are without destinations after a reload of the page, because then nobody has chosen a continent.
- When the continents can't be loaded and somebody tries again, the dates and guests that were entered stay. The original goes back to those of the last search.
- Several trips can be deleted at the same time. The original ignores the second one until the first is gone.
- If a trip was deleted and only the new list can't be loaded, the home screen says that loading failed. The original says that deleting failed, and keeps the trip on the screen.
- A trip from 12 June to 11 June of the next year is "12 Jun - 11 Jun". The original compares only the months and shows "12 - 11 Jun".
- A booking of a place that the server doesn't list is an error on the screen. The original throws an exception that nobody catches.
- The name of the user is asked for again after signing out. The original keeps the name of whoever was there first.
- Each status from 200 to 299 is a success, because `http` of the library says so. The original wants exactly 200, 201 or 204.
- The title of the search is a heading. In the original it stands in a field that can't be used.
- Numbers of trips and texts are in German when the device is. The original has English only.

Not good yet:

- From right to left, the arrows on the buttons and the arrow keys in the calendar keep their direction. A component can't ask for the direction of writing.
- "Share Trip" says nothing when the text was only copied. The library doesn't tell which of the two happened.

## How it was tested

- `mosaic check` finds no problems, and `mosaic fmt --check` changes nothing. The checker doesn't look into gestures yet.
- There are 102 tests, and 99 of them pass. 53 are about JSON, dates, the itinerary, booking, addresses, languages, swiping, drawings and the data, and 14 of these ask the demo server and read its answers as the app does. The other 49 use the screens as a person does, with made up places, with those in the app and with the demo server: signing in and out, the whole way to a new trip, sharing, deleting, what is asked only once, and what the screens say when something fails.
- **Three tests fail:** both "should delete booking" and "fail to delete booking". They push a trip away to the side, and `use Push(…)` does nothing yet when the program runs. They pass in a copy in which the row listens to `drag`. That would also take the finger that wants to scroll, so the program doesn't do it.
- The `spec` of a trip on the home screen hasn't been proven.
- 62 of the 102 tests have the name that they have in the original, which has 86. These have no test of their own here: "should load screen", "should load widget" and "should load app", because each other test of a screen begins with that; the four about `Command` with `void` and `bool`, because there is no `Command`; and the nine about `ApiClient` and `AuthApiClient`, because the tests of the server ask the same questions through `api.mos`. "Create booking" and "Open a booking" of the integration tests are there once, and not once for each way to get data. One test of the activities is called "should get destinations from cache" in the original, and "should get activities from cache" here.
- The app was painted by a tool of this repository that isn't finished, with clicks, typing and keys. All screens were looked at with 1280, 700, 390 and 320 pixels, and with 800 by 390, in light and in dark. What was tried there: the whole way from the search to a new trip, once with the mouse and once with the keyboard alone, signing in and out, sharing, deleting, a server that is slow or fails and trying again, no trips, very long names, unknown addresses, German, and right to left.
- Swiping was tried in such a copy there, too, because that tool doesn't know gestures.
- **Nobody has seen anything move.** The transitions of colors and rows are written, but the tool shows only their ends.
- The app hasn't run in a browser or as a program of its own.

## Worth reading

- `trips.mos` with `local_trips.mos` and `server_trips.mos`: one interface, two ways to answer, and the two lines in `main.mos` or `server.mos` that choose.
- `remote_tests.mos`: how the memory of `ServerTrips` is tested through a screen, with a server that counts.
- `places.mos` and `frame.mos`: addresses as an enum, and who may see which.
