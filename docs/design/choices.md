# What this implementation chose

The [specification](../../spec) leaves some things to whoever implements the language. It marks each of them as an "Implementation choice", and its first chapter asks an implementation to say what it chose. That is this page, in the order of the chapters.

There are three ways to run a program: the *interpreter*, behind `mosaic run`, `test`, `render` and all other commands that show a program; *pages*, which `mosaic build` makes for the web; and *native programs*, which it makes for everything else. Where nothing else is said, a row holds for all three. Whoever adds a choice to the specification adds a row here, and whoever changes the code behind a row changes the row.

## The language

| Section | What is open | What was chosen |
|---|---|---|
| 2, Reading characters | The version of Unicode for names | 18.0, with the tables of the package `unicode-ident` |
| 3, Reading the productions | How a parser works | By recursive descent. It looks ahead and never goes back, so its time grows with the length of the file. It reads many forms of other languages, only to say what to write here |
| 3, Other errors | How many mistakes of a file are reported | One message for each mistake, up to 10,000 in a file. After a mistake the parser goes on behind it, inside of the same brackets |
| 4, Values and variables | Whether values share memory | Texts, lists, maps and sets are copied when one of several owners changes them. The interpreter and native programs count the owners, and on pages a list remembers its only one. Who is alone changes a value in place |
| 4, Text and colors | The version of Unicode for the functions of texts | 18.0 in the interpreter and in native programs, with the tables of `mosaic_text`. On pages, that of the browser |
| 4, Built-in traits | Which of two fields with the same name in JSON gets which entry, in a generic function | In the interpreter and in native programs, each field gets its own value back from what `encode` wrote. On pages the first of them gets the last value, and `decode` fails because the other has none |
| 4, Built-in traits | The text of `JsonError.message` | Short English sentences, such as `there is no "price"` and `the text ends too early`. Programs shouldn't compare them: `path` says where the mistake is |
| 5, Calls that are computed while compiling | The largest value that is written into the program | 50,000 parts. A number is one part, and so is each item of a list and each 32 bytes of a text |
| 5, Which matches are complete | How missing values are found and listed | With a table of the patterns and at most 1,000,000 steps. At most 50 missing patterns are listed, with at most 4 alternatives inside of one |
| 6, Functions | How many calls can be active, and how much memory a program may use | 10,000 calls in the interpreter, or fewer when what it calls itself, such as a `layout` or `==`, takes more than 1 MB of stack. A native program uses the stack that the system gives to it, up to 64 MB, less 256 KB. On pages the browser decides, and the error is its own. Memory is as much as the system gives. In the interpreter, a single list or text can have 2 GB |
| 6, Purity and needs | When pure code runs again, or not at all | `mosaic build` computes calls with known arguments while compiling, and leaves out calls that can't stop the program if nobody uses their value. With `--develop` it only computes what is constant as a whole |
| 8, Computed values | How long a value is kept | Until something that was read for it has changed. Then it is computed when somebody asks for it |

## Views and what is painted

| Section | What is open | What was chosen |
|---|---|---|
| 9, Built-in views | Which items a long list has | In windows, those up to half of the visible height away, and at least 200 px. On pages, those less than one screen away, and they stay until they are two away. An item whose height isn't known yet counts as high as those that are, on average, and as 40 px as long as there are none |
| 11, Placing along the line | For which values and sizes content that sticks out is looked for | By `mosaic prove`: for windows of at least 320 by 256 px, for widths up to 7,680 px, and for texts of usual length. At most 4 lines of a component are reported |
| 11, Rounding | Calculating with binary32 numbers | The interpreter and native programs do (`mosaic_layout`). On pages the browser lays out, with its own numbers |
| 11, Custom layouts and drawing | How often `arrange` is run | While boxes are computed, a child that is asked again about one of its last 64 widths isn't measured again. So `layout`s inside each other don't run twice as often for each one around them |
| 11, Custom layouts and drawing | The numbers of `pixel` | 32 bits and at most 65,536 rounds for a pixel, on the graphics card and in native programs without one. Without a card, the interpreter and pages compute with 64 bits and don't count the rounds. A pixel whose function stops is magenta while developing, and clear in a finished program |
| 12, Fonts | Text without `shaping` | Only programs that are built for terminals and nothing else are without it, because the terminal joins the letters |
| 12, Editing | Shortcuts of the platform, and what a step is | On pages the browser edits, with its shortcuts, its menus and its steps. Elsewhere letters that are typed one after the other are one step, and so are those that are deleted one after the other. Everything else is a step of its own. The last 500 are kept, with at most 4 MB of text |

## Input and time

| Section | What is open | What was chosen |
|---|---|---|
| 13, Events | Joining movements | The implementation itself joins none. Some systems do, and browsers send one movement for each frame |
| 13, Presses and claims | Scrolling by the system | On pages the browser scrolls and decides. Elsewhere the rules of the chapter hold without an exception |
| 14, Cells and dependencies | How often pure code runs | A computed value once after each change of what it read, and only if something asks for it. What `mosaic build` has computed already doesn't run |
| 14, Updating views | How pieces are found that are out of date | A change leaves marks at the components and blocks that read the cell, and at those around them. An update goes only where there are marks |
| 14, Layout and mounting | When frames happen | When something has changed or moves, with the next picture of the screen. On pages the browser says when. A test makes a frame whenever it asks for something |
| 14, Stopping | What a release build does after a stop | A native program writes the code, the message, the place and the number of the turn to the standard error output, and ends. A page writes the code and the message to the console, and keeps what it shows |
| 15, Waiting for the world | How late a timer fires | As late as the system wakes the program. Browsers wake pages that nobody sees more rarely |
| 15, Work in the background | How many works run at the same time | One in the interpreter, between the turns, and for about 4 ms of each frame. Programs that use `in_background` can't be built yet |
| 15, Cancellation | Whether a dropped request goes on | A page and a native program give up the request, which the server may have got already. What was asked of files still happens. A file is written beside the old one and then takes its place, so nobody finds half of one |

## Promises

| Section | What is open | What was chosen |
|---|---|---|
| 16, Meaning of an assertion | Assertions outside of the part that must be decided | [`proving.md`](proving.md) says how they are decided. Where there is no answer, `spec.unknown` names what couldn't be decided. Of the examples for a refuted assertion, one is shown in which the mistake can be seen, by at least 1 px, and of those the one with the fewest items and with a width near 320, 768 or 1,280 px |
| 16, Meaning of an assertion | Commands without proofs | `mosaic prove` proves. All other commands leave it out, and don't say so yet |
| 16, Budgets | Profiles of devices | Only `.mid_android`, and no command measures budgets yet |
| 16, Weakening | Which version is the old one | The comparison is there (`mosaic_prove::weaken`), but no command makes it yet |
| 16, Weakening | Which other specs count as strong enough | None: only the rules of the chapter count |
| 17, Verification | How all inputs are covered | Parts of the result that depend on the same bits are tried together, and the others one by one. The sum of these can be 2³² |
| 17, Verification | For which kernels the solver finds an answer | For those that a comparison of polynomials, trying up to 2³² inputs, or a search in circuits decides. [`proving.md`](proving.md#kernels) has the steps |
| 17, Verification | Which inputs `sampled` tries | First all combinations of the ends, zero and one, and then a mix of them with small numbers and those near powers of two. The seed is fixed, so they are the same each time |
| 17, Selection | Which body runs | In the interpreter and on pages always the reference. In a native program `portable`, unless it can stop, and for `over` the version for the processor. `self.speedup` isn't measured yet, so `keep if` leaves no version out |

## Outside

| Section | What is open | What was chosen |
|---|---|---|
| 18, Extern blocks | Libraries on other targets | A page calls JavaScript, and stops with `extern.failed` at a function in another language. A native program calls C and Rust, and has no engine for JavaScript yet. The interpreter loads no library |
| 18, Handles | When a handle is closed that nobody closed | In native programs as soon as nothing refers to it. On pages when the browser cleans up, or never |
| 18, Platform views | Classes for other targets | Only pages have platform views yet, with a class in JavaScript |
| 18, Exporting | Libraries | `mosaic build --lib` makes one with a header for C. Each function begins with the name of the component, as in `track_row_view`, or with `mosaic_` if it is for all of them |

## Tests, tools and the first screen

| Section | What is open | What was chosen |
|---|---|---|
| 19, Running tests | How many steps a test may take | 500 million. There is no limit for the time |
| 19, The accessibility tree | What assistive technology is told in addition | In windows: which one of how many an option, an item of a list, a radio button, a tab, an item of a menu, a row or an item of a tree is; the text next to a control without a name, if it has at most 100 characters; which list a field with suggestions belongs to; and the places of the letters. On pages the browser works out what the elements of HTML say by themselves |
| 19, Exploration | How `judge` measures, and with which values | Contrast, alignment, rhythm, hierarchy, balance and density, each between 0 and 1. The comments of `Measures` in `mosaic_interp` say what each one counts. Values are made from the names and types of the properties, and are the same each time |
| 20, The first screen on the web | What the HTML has | The first screen for a window of 1280 by 800 px and a visitor with English, with at most 12 conditions. A visitor for whom one of them is false gets an empty page, which the script fills. So does everybody if the screen depends on the time or has more than 1 MB |
| 20, Optimization | What stays when files change | The state of a component with the same path, if the state has the same name and type. Everything else is made anew, and what is lost is said |
