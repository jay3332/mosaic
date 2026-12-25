# Nibble, a shop for snacks

A shop to look at: collections of snacks to scroll through, a page for each snack with a header that folds itself up, a search, filters, and a cart whose rows can be swiped away. Its point is the look. It has a theme of its own with gradients, light and dark, layouts of its own, and parts that move from a card to its page.

## Where it comes from

Jetsnack in [android/compose-samples](https://github.com/android/compose-samples/tree/main/Jetsnack), commit `924e1b5` of 4 December 2026, written in Kotlin with Jetpack Compose. Copyright 2020-2025 The Android Open Source Project, under the Apache License 2.0, which is in [LICENSE](LICENSE). The original has no `NOTICE` file.

Every file in `src/` was translated and changed, or written for this translation. The first two lines of each file say which. This program isn't made or approved by the authors of the original.

## Lines

| | Files | Lines | Without blank lines and comments |
| --- | --- | --- | --- |
| Original, app without the widget | 39 `.kt` files | 6,010 | 4,966 |
| Original, widget (not translated) | 11 `.kt` files | 1,407 | 886 |
| Original, tests | `AppTest.kt` | 63 | 33 |
| Mosaic, app | 22 files in `src/` | 1,936 | 1,534 |
| Mosaic, drawings | `pictures.mos`, `sweet_pictures.mos`, `salty_pictures.mos`, `fruit_pictures.mos`, `shapes.mos` | 919 | 834 |
| Mosaic, tests | `tests.mos`, `app_tests.mos` | 412 | 347 |

A line counts if something other than a comment stands on it. The 4,966 lines of the original include 891 imports and about 300 lines of previews, which the port doesn't have. The drawings have no counterpart there, because it has photographs. The icons and texts of the original are in XML files, which aren't counted.

## What became what

| Original | Mosaic | Why |
| --- | --- | --- |
| `JetsnackColors`, `LightColorPalette`, `DarkColorPalette`, `debugColors` | `theme Nibble` in `theme.mos` | Light and dark stand beside each other at each color. `blend` is a group of tokens of its own, for the gradients |
| `offsetGradientBackground` with `TileMode.Mirror` | `part_of` in `paints.mos` | A pure function works out the colors that a card or the header shows. It has tests |
| `diagonalGradientTint` with `BlendMode.Plus` | `RingButton` in `controls.mos` | The same trick with `blend:`, on two boxes. `.lighten` in place of `Plus`, because thin lines get too pale when colors are added to them |
| `JetsnackButton`, `IconButton` and `Text` with the same size and color again and again | `template Gradient for Button`, `Round for IconButton`, `Above for Heading` in `controls.mos` | The controls of the library keep what they do, and only look different |
| `SnackDetail.kt`: `Title` and `Image` with a `scrollProvider`, `CollapsingImageLayout` | `layout CollapsingHeader` with `title_top`, `collapsed`, `picture_place` | One layout places all three parts. Where they go follows from the scroll position by pure functions |
| `SnackSharedElementKey`, `LocalSharedTransitionScope`, `LocalNavAnimatedVisibilityScope`, `OverlayClip` | `shared: shared_name("picture", address)` | A name is enough. Nothing has to be passed down |
| `JetsnackBottomNavLayout`, `JetsnackBottomNavItemLayout`, `JetsnackBottomNavIndicator` | Two rows on top of each other in `BottomBar` | `1fr` and `2fr` can be animated, so the ring and the tabs need no layout |
| `SwipeToDismissBox` in `SwipeDismissItem.kt` | `gesture Push`, `SwipeToRemove`, `leaves`, `sign_behind` in `swiping.mos` | The library has nothing like it. When a row leaves and how it looks until then are pure functions |
| `Layout` in `SearchCategory` | `layout PictureAndText` | The same, in 10 lines |
| `VerticalGrid` in `Grid.kt` | `Grid(columns: .fit(min: 128px))` | It is in the library, and gives a wide window more columns |
| `CartViewModel`, its factory | `struct Order` and `service cart` in `cart.mos` | The rules are in a struct without a screen |
| `SnackbarManager`, `JetsnackScaffoldState`, `JetsnackSnackbar` | `service snackbar` and `Snackbar` in `snackbar.mos` | Everybody can call `snackbar.show(…)` |
| `SearchState` with `LaunchedEffect`, `collectLatest` and `searching` | `async computed results = search(query)` | A new question cancels the old one, and `results is .loading` shows the spinner |
| `searchDisplay` | `display_of` in `search_repo.mos` | A pure function with a test |
| `JetsnackNavController` with `saveState` and `restoreState` | `step_to` and `section_of` in `places.mos`, `layout OneOf` in `home.mos` | The four sections stay alive, and one of them is placed. So they keep where they were by themselves |
| Two `NavHost`s | `route "/*rest" => Shell()` | The sections stay below the page of a snack, so that its picture can go back there |
| `R.drawable.cupcake` and the other photographs | `draw SnackPicture(name)` | One function from a name to a drawing |

## What was left out, and what is different

Left out:

- **The widget for the home screen** (`widget/`) with its receiver, and the empty activity that it opens. Mosaic can't make widgets for a home screen.
- **The photographs, the fonts Montserrat and Karla, and the logo.** The 28 snacks and the empty plate are drawings. The fonts are those that the Mosaic theme brings.
- **The names of the original.** The shop is called Nibble. "Android's picks" are "Our picks", "Popular on Jetsnack" is "Popular on Nibble", and "Android's favorite (default)" is "Our favorite (default)", with a heart. Two snacks with names of brands became a kulfi and an oatmeal cookie. The delivery goes to an address that doesn't exist.
- The previews of each part.

As in the original, these do nothing yet: the arrow beside the name of a collection, the button for the address, the categories of the search, the plus in the search results, "Add to cart" and "Checkout". The filters can be set, and no list follows them. Every fifth change of an amount fails on purpose, to show the message.

Different on purpose:

- A row that was swiped away is really gone from the cart. In the original it only disappears, and still counts in "Order (3 items)" and in the total.
- "Reset" in the filters works. In the original it does nothing, and can't be seen: the title takes its room, and it has the color of the page.
- The snacks below the description of a snack open their own page. In the original a press on them does nothing. Whoever comes back from there finds the page before it at its top.
- A section keeps its place and its words also after Back. In the original this is so only with the bar at the bottom.
- Every section and snack has an address. One that isn't known shows the start page. In the original, a snack that doesn't exist stops the app.
- Prices are always in dollars and written as in the US. The original shows the same numbers in the currency of the phone's country, so that $2.99 becomes 2.99 euros.
- "A tag line" stood below 22 snacks. Each has a short text of its own now. The six snacks without one still have none, and the search results leave no empty line for it.
- The button "Back" on the page of a snack is darker, so that it can be seen on every color behind it.
- The colors of the header aren't blurred. They go over into each other so softly that no blur is needed.
- The title of a snack ends before the small picture, with `…` if it is long. In the original it goes on behind it. While the picture is on its way, a long title is behind it here too.
- The slider for calories shows its number, as sliders of the library do. "per serving", which stands beside the title in the original, is its label.
- The section that is left disappears at once, and the new one appears gradually. In the original both happen at the same time.
- "1 item" stands above one result and not "1 items". "LifeStyle" is "Lifestyle", "Vegitarian" is "Vegetarian", "My Cart" is "My cart", and "Remove Item" is "Remove item".
- For screen readers, the arrow in the search field is called "Clear" and not "Back", because it empties the field.
- In a wide window there are more columns of categories, and a description isn't wider than 720px. In a window of 320px, the amount goes below the price. The ring in the bar at the bottom is 16px wider, so that "MY CART" fits into it there.
- All that can be pressed can be reached with the keyboard, and shows the focus.

Worse than in the original: a picture that goes back to its card is cut off by the row that the card scrolls in, until it is there. In Compose it goes above everything.

## How it was tested

- `mosaic check` finds no problems, and `mosaic fmt --check` changes nothing. The checker doesn't look into gestures yet.
- There are 33 tests, and 32 pass. 21 only call functions: prices, collections, gradients, the header at each scroll position, swiping, the cart, addresses and the way between the sections, filters and the search.
- 12 render the whole shop and use it: the way through the sections, to a snack and back, the search, the cart and its messages, the filters, and a small window. Three of them are all tests of the original, with their names.
- **Swiping doesn't work yet.** Mosaic leaves gestures out of a program, so a row that is pushed aside stays where it is. "a row leaves the cart if it is pushed far enough" doesn't pass for this reason. In a copy in which `on drag` takes the place of the gesture, all 33 tests pass.
- Every page was looked at with a tool that draws the program in one state after the other: light and dark, 320, 360, 390 and 1280 pixels wide, from right to left, and with the focus of the keyboard. The original's pictures in `screenshots/` lay beside them.
- **Motion hasn't been seen.** The tool shows where things end up. So the springs, the parts that go from a card to its page and back, and the slow colors of the header are written by the specification only. Swiping was seen in the copy with `on drag`.

## Worth reading

- `collapsing_header.mos` and the `Scroll` in `snack_detail.mos`: a header that follows the scroll position with three small functions and one layout, and no value that has to be kept in step.
- `bottom_bar.mos`: the ring takes the same parts of the width as the tabs, so both move alike and nothing is measured.
- `controls.mos`: three templates give buttons and headings of the library the look of this shop.
- `swiping.mos`: a gesture that leaves the scrolling to the page. What it means for the row is worked out beside it, without a screen.
