# Conduit

A place where people publish articles, read those of others, like them, follow each other and talk below the texts. It is the "RealWorld" example, which many teams have built with the same server and the same pages, so that tools can be compared. This one is called Commonplace, after the commonplace book, in which people used to collect what they wanted to remember.

## Where it comes from

[rtfeldman/elm-spa-example](https://github.com/rtfeldman/elm-spa-example), commit `cb32acd` of 8 November 2019, written in Elm. Copyright (c) 2017-2018 Richard Feldman and contributors, under the MIT license, which is in [LICENSE](LICENSE).

The articles, the people and the comments of the demo are written for this port, and nobody in them is real.

## Lines

| | Files | Lines | Without blank lines and comments |
| --- | --- | --- | --- |
| Original, app | 33 `.elm` files in `src/` | 5,794 | 3,726 |
| Original, tests | `tests/RoutingTests.elm` | 100 | 72 |
| Mosaic, app | 26 files in `src/`, without the `test` blocks | | 2,318 |
| Mosaic, demo server and its articles | `demo.mos`, `demo_server.mos`, `demo_articles.mos`, `demo_people.mos` | | 743 |
| Mosaic, tests | `markdown_tests.mos`, `server_tests.mos`, `screen_tests.mos`, and the `test` blocks in the other files | | 779 |

All files of `src/` together have 4,573 lines. About 600 lines of the app read and show Markdown, for which the original uses a package.

## Try it

The app opens with the demo server, so it needs no network. Sign in as `ana@example.com` with the password `tidepool`, or make an account. What you change is kept on your computer, passwords as well and as plain text, so don't use a real one.

`provide http = DemoHttp()` in `main.mos` is, with its import, the only line that knows about the demo. Without it the app talks to the address of the real server, which is in `api.mos`. That hasn't been tried.

## What became what

| Original | Mosaic | Why |
| --- | --- | --- |
| `Main.elm` with a `Model`, a `Msg` and a `case` for each page | `route` in `app`, in `main.mos` | Nothing passes messages on. The router keeps a screen when only the slug in the address changes, so `Fresh` in `page.mos` makes a new one |
| `Route.elm` | `enum Place` with `path` in `places.mos` | Links take their address from here. Reading an address is the work of `route` |
| `Session.elm`, `Viewer.elm`, and the ports in `index.html` | `service session` | Each screen that needs it says `consume session`. In the original every page has `toSession`, `GotSession` and a subscription |
| `Api.elm`, `Api/Endpoint.elm` | `struct Ask<T>` in `api.mos`: a request and a way to read its answer | It can be tested without sending it |
| `Cmd` for a request that changes something | `submit` with `service outbox` | A task ends with the component that starts it. What was sent has to arrive when the reader goes on |
| `Loading`, `LoadingSlowly`, `Loaded`, `Failed` in five pages, `Loading.slowThreshold` | `async computed` and `Loaded` with `Slowly` in `waiting.mos` | The half second before a sign of waiting is one component |
| `Json.Decode.Pipeline` in `Article.elm`, `Author.elm`, `Profile.elm`, … | Structs in `replies.mos` that look like the JSON, and functions that make the types of `models.mos` | The names of the server, such as `tagList`, are changed in the text before |
| `Author` with `IsFollowing`, `IsNotFollowing`, `IsViewer` | `enum Bond` in `Author` | The same three cases without a copy of the author in each |
| `Article Preview` and `Article Full` | `Article` and `Story` | A `Story` is an article with its body |
| `TrimmedForm`, `validate`, `Problem` in four pages | `Checked<F>`, `check()` and `Problem` in `forms.mos` | What sends a form takes only a `Checked` one, so the check can't be forgotten |
| The seven cases of `Status` in `Editor.elm`, and the views of `Login`, `Register`, `Settings` | `FormPage<T>` | Checking, sending once and showing what is wrong are the same everywhere |
| `Article.Body` with `elm-explorations/markdown` | `markdown.mos`, `inline.mos`, `reader.mos` | Mosaic has no Markdown. The text becomes views and never HTML |
| `PaginatedList.elm`, `Feed.elm` | `ArticlePage` in `models.mos`, `ArticleList` | One component for the first page and for profiles |
| `Article.favoriteButton`, `Author.followButton` with their messages in three pages | `Optimistic<T>` in `optimistic.mos` | It shows the change at once and takes it back when the server refuses |
| `Avatar.src`, `Asset.elm` | `Avatar` of the library | Without a picture it shows the first letters of the name |
| `Timestamp.elm` | `read_time` and `long_date` in `wire.mos` | "February 14, 2018", where the reader is |

## What the original protects, and what is protected here

`Username`, `Slug`, `Email` and `Cred` are types that only their own module can make or open. The token can only be read in `Api.elm`, and an article only comes from the server.

Mosaic has types of their own, so a `Slug` can't be given where a `Username` is wanted. But it can't hide what is in them: every file could read `token.secret` or write `Slug("made up")`. That the token is only read in `api.mos` and `session.mos` is an agreement here, and not something that the checker makes sure of. `Email` is a plain text in the forms.

## Markdown from strangers

What somebody writes becomes headings, lists and words as views. There is no HTML in between, so `<script>` is a text like every other. The one thing that could do harm is the address of a link. `safe_link` in `pieces.mos` lets through `http`, `https`, `mailto` and places in this app. The words of every other link are shown without a link.

Pictures in articles are loaded from wherever the address leads, as in the original. Whoever has put them there learns that somebody has read the article.

## What was left out, and what is different

Left out:

- **The look, the icons and the pictures.** The original uses the style of the RealWorld project, a smiley for people without a picture, and drawings for "loading" and "not found". The license names only the code, so this port has its own look and copies none of them. The name and the texts at the bottom of the page are its own, too.
- **Links by reference in Markdown.** They are shown as they were written. So are tables and HTML.
- `Log.error`, which does nothing in the original.

Different:

- **Hearts and following show at once.** The original waits for the server. If it refuses, the button goes back and a message says so. On the page of a person, the original says nothing then.
- **Only one message for each failure, and it goes away by itself.** The original collects them in a box with an "Ok".
- **Deleting an article asks first.** In the original one click is enough.
- **When the comments can't be loaded, the article stays.** The original takes it away.
- **A comment that couldn't be sent can be sent again.** In the original its button stays disabled.
- **A new list begins at its first page.** The original keeps the number of the page when another tab is chosen. An answer that comes late can't replace a newer one either.
- **When a list can't be loaded, its tabs stay**, and "Try again" is below every such message. The one for the article in the editor is "Error loading article." and not "Article failed to load."
- **A slow page of a person shows that it is loading.** The original means to, but its message only reaches the list.
- **An empty list says so.** The original shows nothing.
- **The spaces around a comment are cut off, and one of only spaces isn't sent.** The original only stops a comment that is empty.
- **Without a network, a form says "No internet connection".** The original says "Server error" for all failures. When the server lists its reasons and the list is empty, the original says nothing, and this app says "Server error".
- **A heart that is on says "Unfavorite Article".** The original says "Favorite Article" in both states, and shows the state by the color.
- **When somebody signs in or out in another window, the first page begins again** with the list that fits. The original keeps the list that was there.
- **Another page of a list begins at its first article**, and the focus goes there. The original scrolls to the top of the window.
- **The editor shows what the server says** when it refuses an article, and "Error saving article" only if it says nothing.
- **The field for tags is disabled when an article is edited.** The original lets people change them and doesn't send them.
- **The settings forget old problems** when they are sent again. The original keeps adding to them.
- What is wrong is written below its field and begins with a capital letter. What belongs to no field stands above the form.
- An article shows its description and its tags. The original shows them only in lists.
- "My Articles" is "Articles" on the profile of somebody else, whose title is always "Profile — " with the name.
- Lists have no "Read more...", and long rows of pages are shortened.
- On a phone the tags are above the lists and not below them, and most links of the bar are in a menu.
- The window is called "Home - Commonplace" on the first page. In the original it is "Conduit - Conduit".
- The bar marks "Sign in", "Sign up" and "Settings", too. The original has the code for it and doesn't use it.
- Addresses are `/article/a-title` and not `#/article/a-title`.
- A click on "Home" while it is open doesn't load the lists again.
- Other windows notice within a second that somebody has signed out, because they look at what is kept. The original is told by the browser.

Kept, although it surprises:

- When the server says that a token isn't valid any more, nobody is signed out. The page only says that something couldn't be loaded or saved, and what was written stays in the form.
- A link to `/logout` signs out whoever follows it, also when a stranger has put it into an article.
- Whoever leaves the form for signing in before the server has answered isn't signed in. The settings are saved in the same case, but the bar goes on with the old name.

## How it was tested

- `mosaic check` finds no problems, and `mosaic fmt --check` changes nothing.
- There are 72 tests, and all of them pass. 12 of them send what the app sends to the demo server and read the answers as the app does: accounts, lists, pages, hearts, following, articles, comments and settings. 13 are about Markdown.
- 15 of them render: the lists and their tabs, an article with its heart and its comments, deleting an article, signing in, what strangers see, the signs of waiting and of failing, and what Markdown looks like.
- The nine tests of the original read addresses. "every address leads to its screen" does that here: it opens the app at each address and looks at what the window is called. "addresses" is the other direction, in which the app writes them.
- The app was painted by a tool of this repository that isn't finished, with clicks and typing. All screens were looked at in a width of 1280 and 390 pixels, in light and in dark, and the first screen and the form for signing in at 320 as well. What was tried there: signing in with wrong and right passwords, a new account, tags, pages, hearts, following, comments, publishing, changing and deleting an article, the settings, unknown addresses, a server that is slow or refuses, no articles, 1,000 articles, and names of 80 letters.
- That tool painted all text without serifs, so nobody has seen the titles and the articles in the letters that the theme asks for.
- The app hasn't run in a browser or as a program of its own.

## Worth reading

- `optimistic.mos`: a change that shows before the server has agreed. `Guess` holds the rules, with tests, and the component gets everything else as functions.
- `form_page.mos` with `forms.mos` and `accounts.mos`: four forms that only say which fields they have.
- `demo_server.mos` and `server_tests.mos`: a server as a struct with one function, and tests that go the whole way without a network.
