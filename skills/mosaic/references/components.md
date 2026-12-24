# Which component to use

`mosaic docs <name>` shows properties, events and an example. All of these follow the theme, work with keyboard and assistive technology, and look right in light, dark and in a terminal. Prefer them to building your own from `Box`.

| Need | Use | Not |
|---|---|---|
| The one main action | `Button(use Primary)` | Two primary buttons side by side |
| Other actions | `Button`, `Button(use Quiet)`, `IconButton(icon: .pencil, label: "Edit")` | A clickable `Text` |
| Destroying something | `Button(use Danger)` in a `Dialog`, or do it and offer "Undo" in a toast | A dialog for everything |
| Going somewhere | `Link`, `NavItem`, `Tabs`, `Breadcrumbs`, `Pagination` | `Button` with a `router.push` |
| Going wherever a whole card leads | `CardButton` | A card with an `on click` and a button inside |
| Short text | `TextField`, `SearchField`, `NumberField` | `TextInput`, which has no look |
| Long text | `TextArea` | |
| Yes or no in a form | `Checkbox` | |
| A setting that acts at once | `Switch` | A switch that needs "Save" |
| One of 2 to 5 short choices | `Segments`, or `RadioGroup` when they need explaining | `Select` |
| One of up to about 15 | `Select` | |
| One of many | `Combobox` | `Select` with 200 entries |
| A date | `DateField`, `Calendar` | Three number fields |
| An amount where the exact number doesn't matter | `Slider` | |
| Several actions behind one button | `MenuButton`, `Menu` with `MenuItem` | |
| All commands of an app | `CommandPalette` | |
| Something needs an answer first | `Dialog` | |
| A longer side task or details | `Sheet` | A dialog that scrolls |
| Something attached to a control | `Popover` | |
| The name of an icon button | `Tooltip` inside it | A tooltip with important information |
| It worked | `toasts.show("Saved", tone: .success)`, with one `Toasts()` in the app | A dialog |
| Something on this page needs attention | `Callout(tone: .warning)` | |
| Loading, first time | `Skeleton(rows: 4)` | A spinner in the middle of an empty page |
| Loading after a press | `Button(busy: saving)` | |
| Nothing there yet | `EmptyState` with the action that changes it | An empty area |
| It failed | `ErrorNote(message: …, on retry => …)` | "Something went wrong" without a way on |
| Things with a title and a line of text | `RowList` with `ListRow` | A `Table` |
| Things with the same facts to compare | `Table` | Cards |
| Folders and files | `Tree` | |
| One number that matters | `Stat` | A chart |
| Change over time, comparison | `Chart`, `Sparkline` | `Donut` for more than 5 parts |
| State of a thing | `Badge(tone: .success)`, `Dot` | Color alone |
| People | `Avatar` | |
| A frame around related things | `Card` | Cards in cards |
| The page itself | `SidebarLayout`, `Page`, `Section` | |
| More, on demand | `Disclosure` | |
| Steps of a longer task | `Steps` | |
| Two resizable parts | `SplitPane` | |
| Files from outside | `DropZone` | |

**Icons.** `Icon(.trash)`. There are about 2,200, from Lucide. `mosaic icons delete` finds them by meaning. Icons next to words say the same as the words, or are left out.

**Names of tones.** `.neutral .accent .success .warning .danger`, for `Badge`, `Callout`, `Dot`, `toasts` and others.

**Slots.** Properties of type `View` take one view: `Page(title: "Team", actions: Button { "Invite" }) { … }`. For several, wrap them in a `Row`.
