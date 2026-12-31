# `sign_in`

Signing in with any service that speaks OAuth 2, in Mosaic: the browser of the system, an authorization code with PKCE, tokens in the keychain, and one renewal at a time. [The design](../../docs/design/sign-in.md) says which rules it follows, and what is still missing.

It was tried in tests, with a service that is made up. Nobody has signed in with a real one yet.

```mosaic
import sign_in.{OAuth, Provider, SignInError, TestAccount, account}
import std.http.{HttpError, Response}
import std.ui.{Button, ErrorNote, Skeleton}

const shelves: Provider = Provider(
  authorize: "https://books.example/authorize",
  token: "https://books.example/token",
  revoke: "https://books.example/revoke",
  client: "shelf",
  back: "com.example.shelf:/signed-in",
  scopes: ["books.read"],
)

app Shelf {
  id = "com.example.shelf"
  schemes = ["com.example.shelf"]
  provide account = OAuth(shelves)
  window Main(title: "Shelf") { Door() }
}

component Door {
  consume account
  state problem: SignInError? = none

  async func sign_in() {
    problem = none
    if let .error(why) = await account.sign_in(), why != .replaced { problem = why }
  }

  async func sign_out() {
    if let .error(why) = await account.sign_out() { problem = why }
  }

  Column {
    match account.status {
      case starting {}
      case signed_out {
        Button(use Primary, on click => sign_in()) { "Sign in" }
        if let problem = problem { Text(problem.message, color: color.text_danger) }
      }
      case signed_in {
        Books()
        if account.problem != none { Text("You will have to sign in again next time") }
        Button(on click => sign_out()) { "Sign out" }
      }
    }
  }
}

component Books {
  consume account, http
  async computed books = load_books()

  match books {
    case loading => Skeleton(rows: 2)
    case failed(e) => ErrorNote(message: e.message, on retry => books.reload())
    case ready(text) => Text(text)
  }
}

/// A request that needs a token. If the server doesn't take it, it is sent once more with another one.
async func load_books() -> Result<string, SignInError> needs { account, http } {
  let token = await account.token()?
  var answer = await ask(token)
  if answer is .error(.status(401, _)) { answer = await ask(await account.token(instead_of: token)?) }
  return answer.map(books => books.text).map_error(why => .http(why))
}

async func ask(token: string) -> Result<Response, HttpError> needs { http } =
  await http.get("https://books.example/books", headers: ["Authorization": "Bearer $token"])

test "says why nobody was signed in" {
  let view = render Door() with { account: TestAccount(signed_in: false, fails: .refused) }
  view.find(.button, "Sign in").click()
  expect view.text.contains("Signing in was refused")
}
```

In `mosaic.toml` it is a folder for now: `sign_in = { path = "…/packages/sign-in" }`.

## What there is

| | |
| --- | --- |
| `Provider` | The addresses of the service and what it calls your program. `mistake` says what is wrong with them |
| `account` | The service that everybody asks: `status`, `sign_in()`, `token()`, `sign_out()`, and `problem`, why nobody will be signed in any more at the next start |
| `OAuth(provider)` | The real one, for `provide account = …` in the `app` |
| `TestAccount(signed_in:, fails:)` | The one for tests |
| `SignInError` | What went wrong, with a `message` for people |

- **At the service**, register the program as "public", "native" or "installed", with the address in `back`. If it only gives you something that needs a client secret, that belongs on a server of yours, and not into a program.
- **With a scheme it only works in a program that was installed**, because only then does the system know it. With `back: "http://127.0.0.1/signed-in"` it works with `mosaic run` and on the command line too, but only on computers. Nothing needs `schemes` then, and the service has to allow every port. The browser shows a page that says that one can go back to the program, and the window comes to the front, or asks for attention where the system doesn't allow that.
- **On pages** the tokens are gone when the page is loaded anew. If you have a server, let it sign people in, and give the page a cookie with `HttpOnly`: then you don't need this package.
- **`token(instead_of:)`** is for a token that the server refuses. If several requests are refused at the same time, only the first one renews it.
