# Lookout, a monitor for servers and pages

It asks servers again and again, shows whether they are up as rows of small bars, and has public pages that tell others about it. The original is a server with a database and a web page that talks to it over a socket. The question of this port is what becomes of that socket when there is no server, and the first rows of the table answer it.

## Where it comes from

[uptime-kuma](https://github.com/louislam/uptime-kuma), commit `90ad84f` of 24 December 2026, written in JavaScript and TypeScript with Vue 3. Copyright (c) 2021 Louis Lam, under the MIT License, which is in [LICENSE](LICENSE).

Most texts are those of the original's English file. Its name, its logo and its pictures aren't used. This program isn't made or approved by the authors of the original.

## Lines

| | Files | Without blank lines and comments |
| --- | --- | --- |
| Original, screens that were ported, with their styles | 43 `.vue` files in `src/pages`, `src/components`, `src/layouts` | 11,299 |
| Original, `EditMonitor.vue`, for all kinds of monitors | 1 | 4,057 |
| Original, what the screens share: `socket.js`, dates, theme, router | 12 | 1,375 |
| Original, server: models, calculator, statistics, `util.ts`, push address | 15 | 5,287 |
| Original, what the socket can be asked about pages, maintenance and settings | 3 | 802 |
| Original, the tests that belong to these parts | 7 | 1,099 |
| Mosaic, screens | 23 | 4,243 |
| Mosaic, rules and services | 28 | 2,566 |
| Mosaic, visible texts | `texts.mos` | 403 |
| Mosaic, invented servers with their past | 4 | 573 |
| Mosaic, tests | 6 files, and the `test` blocks in the others | 1,509 |

These files of the original have 22,820 lines, and all of `src` and `server` together 54,034, without the translations. The numbers can't be compared as they are. These files are counted whole, and they also do much that is left out here: `monitor.js` alone has 1,591 lines, with certificates, proxies, the database and other kinds of monitors. Where both do the same, it looks like this:

| | Original | Mosaic |
| --- | --- | --- |
| The calculator of uptime | `uptime-calculator.js`, 527 | `uptime_calculator.mos`, 130 |
| The bar of beats | `HeartbeatBar.vue`, 619 | `beat_bar.mos`, 151 |
| The chart of answer times | `PingChart.vue`, 575, on top of Chart.js | `ping_chart.mos` and `chart_points.mos`, 482 |
| The list of monitors | `MonitorList.vue`, `MonitorListItem.vue` and the filters, 1,093 without them | `monitor_list.mos`, `monitor_row.mos` and `tree.mos`, 580 |
| Tags | `TagsManager.vue`, `TagEditDialog.vue` and `settings/Tags.vue`, 1,066 | `tag_editor.mos`, `tag_settings.mos` and `tags.mos`, 310 |

## Try it

`src/main.mos` starts with the invented servers of a ferry line and a past of up to a year. Nothing is asked over the network. After about a minute and a half, "Booking" goes down for a while, so one can watch it happen.

With `StoredArchive()` instead of `DemoArchive()` and without `DemoHttp()`, it begins empty, asks real servers and keeps what it finds.

## What became what

| Original | Mosaic | Why |
| --- | --- | --- |
| **`src/mixins/socket.js`**, 835 lines, mixed into the root component: the state of everything, 32 `socket.on` handlers, 20 functions that send something and wait for `{ ok, msg }` | Gone. `service config` (what somebody has entered) and `service monitoring` (what was measured), and `wall` for the time and its zone | The mixin is a copy of the server's state that is kept up to date by messages. Without a server there is one state, and a view that reads it follows by itself. What is left are the questions "what was entered?" and "what was measured?", which change for different reasons and are kept in different places |
| `$root.getSocket().emit("editMonitor", …, (res) => …)` and `toastRes(res)` | A call, such as `config.save_page(page)`, with a `Result<string, string>` where it can fail | The answer is there at once. The screen decides what it says, and not a text from the server |
| `heartbeat`, `avgPing`, `uptime` and `importantHeartbeatList` as four messages for one beat, `beat-state.ts`, `beat-version-throttle.ts` | One line, `records[id] = …`, in `write` of `monitoring.mos` | The four messages, and the versions that keep them in order, exist because the numbers travel apart from each other. A `Record` has the beat, the events and the numbers together |
| `emitter.emit("newImportantHeartbeat")`, and lists that load their pages again | `record.events` | The table shows a list that has grown |
| `Monitor` in `monitor.js`: a row of the database that also asks, waits, writes and tells | `struct Monitor` in `monitor.mos`, `judge` in `checks.mos`, `next_beat` in `beat_rules.mos`, and `monitoring` that does things | The rules are functions from a monitor, the last beat and an answer to the next beat. So retries, "pending", telling again and "upside down" are tested without a clock or a server |
| `isImportantBeat`, `isImportantForNotification`: one long condition with `||`, and a comment with a table | `match (previous, now)` | The table is the code |
| `UptimeCalculator`: a singleton for each monitor, with `LimitQueue`s, a cache of the last bucket, and writing to the database inside of it | `struct UptimeCalculator`, a value with three lists of `Bucket`s | Everything that asks for "now" takes it as an argument. The tests of the original set a date in a static field first |
| `setTimeout(safeBeat, interval)` for each monitor | One loop in `mount` that looks at `due` four times a second | One map says what happens next. Stopping a monitor is removing it from the map. Late answers are known by the number of their question |
| `getHeartbeatList`, `getMonitorChartData`, `stat_minutely`, `stat_hourly`, `stat_daily` | `chart_points.mos`, and the buckets that are there anyway | The chart is worked out from the same buckets as the numbers |
| Chart.js with a plugin for time, and 125 lines of options | `Canvas` in `ping_chart.mos`, `time_marks` and `round_steps` in `chart_points.mos` | The library has a `Chart`, but it spreads its values evenly. This one needs a scale of time, gaps, a band, and marks where a server was down. Points, marks and gaps are lists that are tested, and only the drawing is in the view |
| `HeartbeatBar.vue`: a canvas, a tooltip placed by hand, `ResizeObserver`, keys | `BeatBar` in `beat_bar.mos`: a `Canvas`, `self.width`, and a `Layer` for the note about one beat | The width, and a place for the note that is inside of the window, come from the library. `Tooltip` belongs to a whole view, so it can't follow the pointer from beat to beat |
| `EditMonitor.vue` with a `monitor` object that has all fields of all kinds, and `watch`es that repair it | `Kind` as an enum, `Question` for what is asked, `form_errors` and `tidied` in `monitor_rules.mos` | What may be entered is one function, `form_errors`, which the button and the fields ask. In the original one half is in the form, and the other half in `validate()` on the server |
| `TagsManager.vue`: `newTags`, `deleteTags`, `stagedForBatchAdd`, and a request for each | `labels: List<Label>` in the draft | A draft is a copy. Saving it replaces the list |
| `StatusPage.vue`: `enableEditMode`, `config`, a page that is loaded again when somebody discards | `draft: PublicPage?` in `page_screen.mos` | "Are there changes?" is `draft != page`, and "Discard" is `draft = none` |
| `Maintenance` with `cron`, `duration`, timers that switch it on and off | `struct Maintenance` with `stage(now, offset)` in `maintenance.mos` | Whether something goes on now can be worked out from the time. So nothing has to be switched, and nothing is wrong after the computer has slept |
| Vue Router, `$router.push("/dashboard/" + id)`, `this.$route.params` | `enum Place` with `path` and `of` in `places.mos`, `match` in `frame.mos` | An address that nobody knows is a case of its own |
| Tables of the database, and `knex` in every model | `service archive`, with `StoredArchive` and `DemoArchive` | A test gives the program an archive of its own, and so does the demo. A record is one text, because browsers give a page little room |
| `toPublicJSON` in the models: what a visitor may see | `public_beats` in `record.mos`, `link` in `public_page.mos` | Where server and page are one program, nothing holds back what a visitor shouldn't see. So it has a name and a test, and the public page asks for nothing else |
| `en.json` with keys, `$t("pausedMonitorsMsg", n)` | Constants and functions in `texts.mos`, and `words.mos` for those that the rules need | A text that is missing or gets the wrong value doesn't check |
| `vars.scss`, `app.scss`, `.dark` in each component | `theme Harbor` and `HarborDark` in `theme.mos`, 38 lines | Colors have names for what they mean, `maintained` for example. No component knows whether it is dark |
| JSONata, a library | `query_syntax.mos` and `query.mos`, 440 lines | There is none for Mosaic. It is a small part: paths, filters, operators, 19 functions. Everything else is an error that names what isn't supported |

In short: **the socket keeps two copies of one state alike**, one on the server and one in each open page. Whoever wants several people to look at the same monitors needs that. Whoever watches alone doesn't, and then the mixin has nothing left to do. `service config` and `service monitoring` have about the functions that the socket has, so they are the place where a server could be put behind the screens again. It wouldn't be free: most of these functions answer at once today. With a server they would have to be `async`, and each screen would have to say what it shows while it waits.

## What was left out, and what is different

Left out, as this port is about the heart of it:

- **Accounts**, two factors, keys for programs, the setup of the first start, and everything about databases, Docker and proxies.
- **The other kinds of monitors.** There are HTTP, keyword, JSON query, push and group. The library can only ask over HTTP.
- **The notifications**, 118 kinds. There is one, that of the system. Each monitor can be left out of it.
- **Certificates and domains**: when they end, ignoring wrong ones, and clients with a certificate. `http` says nothing about them. Also OAuth, NTLM, the choice between IPv4 and IPv6, and the limit for redirections, for the same reason.
- `OPTIONS` as a method, which `http` doesn't have, and keeping the answers of servers.
- **Badges**, statistics for other programs, RSS, analytics, domains for status pages, and CSS of one's own. The page doesn't have a server that could give them out.
- **A picture as the logo of a status page.** The first letter of its name stands there.
- **Markdown** in descriptions, incidents and footers. They are plain text.
- Maintenance by a cron rule, by an interval of days and by days of the month. There is once, by weekdays, and by hand.
- Examples in ten programming languages for push monitors. There is the one for the command line.
- Translations. All texts are in `texts.mos`, in English.
- Drawing only the visible rows of a list with hundreds of monitors.
- Of the settings: how long messages stay, whether search engines may show the pages, "Auto Get" for the address of the program, and making the database smaller.
- The number of servers that are down in the icon of the browser's tab. The mark at the top left changes its color.
- Numbers that count up when they change, and the bar of beats by days, which is in the code of the original and is never switched on.
- The weight of a monitor, by which the list is sorted. No screen of the original can change it.

Different:

- **It only asks while it runs**, and one device sees only its own servers. The original runs on a server day and night.
- **In a browser it can only ask servers that allow it**, because a page may not read the answers of others. That is a rule of browsers. In a window of its own it isn't there.
- **150 beats of each monitor are kept one by one**, and older ones only in the buckets for minutes, hours and days. The original keeps all of them for as long as the settings say, a year if nobody changes that. A monitor that is asked every 30 seconds takes 80 to 100 KB, so a browser with its 5 MB has room for about 50.
- **What was kept and can't be read any more** is put aside, and the program begins empty.
- **A push monitor is called with a button**, "Send a call", or by the demo. There is no address that listens. What a call means is the same.
- A push monitor under maintenance says "Monitor under maintenance". The original keeps the words of the caller.
- **Offsets instead of time zones.** The times on the screen follow the clocks of this device, also over a change to summer time. Maintenance is worked out with the offset that holds right now. Another zone can't be chosen.
- What is wrong in a form stands below the field, and in a message. The original shows one message.
- Messages about up and down go away after a while. In the original those about errors stay.
- The numbers at a glance also have "Pending". The table of the last events always has 25 rows on a page. That of the original has more in a high window.
- The search opens the groups in which it finds something, and they can be closed again. A monitor that a search hides is no longer chosen. "Expand All Groups" also opens the groups inside of groups.
- Names are sorted letter by letter, so "Ä" comes after "Z". The language has no order of texts for people yet.
- A monitor that is paused says so and is gray. The page of the original still shows its last state.
- A group has no answer times, so its page has no chart. The original measures how long it took to look at the monitors in it.
- Numbers in forms end at 1,000,000. After saving a monitor its page opens.
- A monitor is moved into a group with the mouse, or by choosing the group in its form.
- Lines of a status page are moved with the mouse or the keyboard, also into another group. The groups themselves are moved with buttons.
- While a status page is edited, its lines show names only, without bars and numbers.
- "Discard" asks when there are changes. Going back in the browser doesn't, because `router` can't hold anybody back.
- Incidents have no pin. Those that go on are at the top, and those that are resolved are below.
- A link on a status page leaves out a name and a password, and leads only to `http` and `https`.
- The line about the whole status page names the maintenance that goes on.
- A maintenance by weekdays that begins or ends inside of a slot shows the rest of that slot. The original shows the whole slot, and counts it in the same way.
- Settings hold as soon as they are changed. There is no button to save them.
- The period of the chart is a row of words, and in a narrow window a list to choose from.
- Incidents of a status page are saved at once, and resolving one is asked about.
- In a narrow window, Status Pages and Maintenance are in a menu at the top, and the settings of a status page above the page.
- The parameter against caches is called `fresh`.
- The smallest, average and largest answer time are a line with a band around it.

## How it was tested

- `mosaic check` finds no problems, and `mosaic fmt --check` nothing to format. The check doesn't look at tests, themes and `app` yet.
- **133 tests have run and passed.** Those of `test-uptime-calculator.js` are there with their numbers, except for the ones about loading from the database and about the date that a test can set. From `test-monitor.ts`, `test-maintenance.ts`, `test-status-page.js`, `test-status-page.ts` and `test-ping-chart.js` came those about the parts that are here. The others are new.
- **8 haven't run, because they render, and nothing can run those yet** (`screen_tests.mos`). What they do was done by hand in the pictures instead, except for a server whose answers change, and for waiting.
- All screens were painted by a tool that runs the program without a window, and looked at. All 22 were painted light and dark, 1280 and 390 pixels wide, and the main ones also at widths between. The tool says what is cut off, too small or hard to read. What is left of that is in the library: the rings around rows of a `Table` and entries of a menu that have the focus.
- In these pictures the following was tried: watching a server go down and come back, adding monitors with odd names and numbers, the errors of the forms, searching, the menus of the filters, choosing several monitors and pausing them, pausing and resuming quickly, tags, the periods of the chart, a new maintenance, deleting with its question, editing a status page, moving its lines and groups, links, incidents, a status page as the first page, making the window narrow and wide again, and all settings.
- With `StoredArchive()`, beginning empty, adding a monitor and 200 seconds of beats were tried in a copy.
- **Not seen in that tool:** dragging a monitor in the list, because it doesn't know a `gesture` of one's own. It was tried in a copy with `on drag`. The theme of a single status page and the choice of light or dark in the settings aren't shown by it either. Both themes were seen by starting the program in them.
- **Not tried at all:** real servers, the notifications of a real system, and a real window. No program made with Mosaic runs there from these files yet.

## Worth reading

- `beat_rules.mos`, 58 lines: what follows from an answer. The two `match`es at the top are the tables that stand as comments in the original.
- `monitoring.mos`: the whole server. `look_around`, `find_out` and `write` do what `beat()` in `monitor.js` does in 670 lines, for fewer kinds of monitors.
- `page_editor.mos`: lines that can be moved between groups, with `gap_at` as the only thing that knows where a line would land.
