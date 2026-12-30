# Signing in

Signing in with any service that speaks OAuth, as the official package `sign_in` in [`packages/sign-in`](../../packages/sign-in/README.md). It is row 8 of [`reach.md`](reach.md). [The report](../work/local/sign-in.md) says what is built.

The rules are three "Best Current Practice" documents: [RFC 8252](https://www.rfc-editor.org/rfc/rfc8252) for programs, [RFC 9700](https://www.rfc-editor.org/rfc/rfc9700) for all, and since August 2026 [RFC 10017](https://www.rfc-editor.org/rfc/rfc10017) for pages.

## What it does, and nothing else

- **One way:** an authorization code with PKCE (`S256`). No implicit flow and no password typed into the program. Neither can be switched on.
- **No client secret.** What is in a program is no secret: programs "MUST be registered" as public clients (RFC 8252, 8.4). A service that wants one all the same, as [GitHub does](https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/authorizing-oauth-apps), needs a server of yours in between.
- **The browser of the system**, opened with `window.open_url`. Never a view in the program: it could read the password, and nobody could see whose page it is (8.12). Some services refuse such views.
- **`state`** is new for each attempt. An answer with another one is passed over, and the program goes on waiting: anybody can open an address of the program, and mustn't be able to end the attempt with it.
- **`iss`** ([RFC 9207](https://www.rfc-editor.org/rfc/rfc9207)) must be the `issuer`, letter for letter, if the program gives one. Then an answer without it is refused, too. A program with two services that don't send it gives each a `back` of its own.
- **Only `https`** for the addresses of the service, but for a server on the same computer. A request for tokens never follows a redirect.

## Tokens

- **On devices** in [`secrets`](secrets.md). If they can't be kept there, they are in memory until the program ends, `account.problem` says why, and nothing is written elsewhere.
- **On pages only in memory.** Every script of a page can read all that the page can, and what is in `localStorage` is still there tomorrow. What is in memory is gone with the tab. That doesn't stop a script that runs in the page now, so load none that you don't know. The person signs in again after the page was loaded anew. RFC 10017 prefers a server that keeps the tokens and gives the page a cookie with `HttpOnly`, and so do we: such a page needs no package.
- **Renewing** happens when somebody asks for a token that has less than 30 seconds left, or says that the server has refused it. The new renewal token takes the place of the old one, because services give a new one each time and take a second use of the old one for a theft (RFC 9700, 4.14). So there is **one renewal at a time**: whoever asks meanwhile waits for it and gets the same token. It belongs to the service `account` and not to the view that has asked, so it ends and is kept also when the view is gone.
- If the service refuses the renewal (`invalid_grant`), the person is signed out. If it can't be reached, nothing is forgotten.
- **Signing out** forgets the tokens here first, and then tells the service ([RFC 7009](https://www.rfc-editor.org/rfc/rfc7009)), if it has an address for that. A renewal that is under way brings nobody back. The person stays signed in with the service in the browser.

## What the core has, and what it lacks

| | There | Smallest addition |
| --- | --- | --- |
| Random bytes | `random`. On pages from `crypto`. Natively from a secret of 128 bits that the system gives, through SipHash-1-3. Nobody is known to predict it, but it wasn't made for keys, and games call it many thousand times for a frame | Built: `random.secret(bytes: 32)`, a text for addresses, from the system each time. If the system gives none, the program stops |
| SHA-256 | `sha256` in `std.hash` | None |
| Base64 for addresses | `base64()`, with other signs | None: three `replace` in the package |
| Coming back into the running program | `schemes` and `arrivals.place` | None |
| A listener for one answer | Nothing | Built: `arrivals.listen(path, work)`, see below |

## The way back

**A scheme of the program**, `com.example.shelf:/signed-in`, on macOS, Windows, Linux, iOS, Android, and on pages that were installed (`web+…`). It must have a dot in it (RFC 8252, 7.1). Two limits: the system knows the scheme only of a program that was installed, so with `mosaic run` nobody comes back. And another program can take the same scheme. PKCE makes what it gets worthless.

**A port of this computer**, `http://127.0.0.1/signed-in` (7.3), on macOS, Windows and Linux: for `mosaic run`, for programs of the command line, and for services that take nothing else there, [as Google](https://developers.google.com/identity/protocols/oauth2/native-app). `arrivals.listen(path, work)` opens it and calls `work` with the address:

- Only on 127.0.0.1, at a port that the system chooses, and only while `work` runs. When the task is cancelled, the port is closed.
- It takes `GET` with exactly this path and hands the place to `arrivals.place`, as a scheme does. It goes on listening after that, because the first answer can have a wrong `state`. Everything else gets 404: browsers ask for an icon, and other programs knock.
- A connection has 10 seconds and 64 KiB for its request, and 16 can be open at once. Browsers open some that never say anything, and send the cookies of all other programs at 127.0.0.1.
- The page is always the same: one sentence in the language of the program, no script, nothing of the address, `Cache-Control: no-store`.
- **It says "You can close this page and go back to the program."** and the program doesn't come to the front by itself. Windows and Wayland let no program do that without a key from who has the front, which here is the browser. macOS would, and a program that jumps to the front on one system of three isn't worth a function yet.
- On pages, on phones and where no port can be had, it gives `none`, and the package says that `back` doesn't fit. A phone stops a program that isn't in front, so the answer would find nobody.

**Not yet:**

| | What for | What it costs |
| --- | --- | --- |
| A session of the system: `ASWebAuthenticationSession` on macOS and iOS, an Auth Tab on Android | The browser appears above the program and closes by itself, and the answer goes to nobody else | One function that waits, one interface number, code for each of the three systems, and somebody with the devices |
| An `https` address of the program | No other program can take it | No code in the runtimes. `mosaic build` writes the entries and the files for the server, on iOS and macOS with a right in the profile. It comes with [`site`](asks-the-system.md) |
| A page of its own on the web, `/signed-in` | Pages that aren't installed | Nothing in the core. The service opens this page in the new tab, and the page hands the answer to the first one through `storage`. The secret of PKCE never leaves the first tab's memory. About 40 lines in the package, and tests in three browsers |

## Left out

Reading an `id_token` (ask the service who it is, with the token), the device flow, DPoP, finding the addresses by the `issuer` (RFC 8414), and signing out in the browser. Nothing here stands in their way.
