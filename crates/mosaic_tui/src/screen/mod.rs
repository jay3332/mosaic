//! What the terminal shows, and the bytes that bring it up to date.

pub(crate) mod graphics;
mod out;
mod palette;
mod scroll;
mod shown;

use mosaic_paint::IRect;
use mosaic_scene::{CellPainter, Frame, Scene};
use mosaic_text::{Cells, FontDb};

use crate::caps::{Capabilities, Graphics};
use crate::color::{Depth, OWN, is_dark};
use crate::draw::{Drawer, Look, Pictures};
use crate::grid::{Cell, Grid, Names, text};

pub(crate) use out::is_same_behind;
use out::{Out, reduce};
use scroll::Scroll;
pub use shown::{Shown, block};

/// Width of a cell in px.
pub const CELL_WIDTH: f32 = 8.0;
/// Height of a cell in px.
pub const CELL_HEIGHT: f32 = 16.0;

/// Longer updates are shown at once, where the terminal can do that. Shorter ones arrive as a whole anyway.
const LONG: usize = 256;

/// Unchanged letters between changed ones are sent again if there are at most this many: moving the cursor takes as much.
const GAP: i32 = 4;

/// This many equal cells are erased or repeated instead of sent.
const MANY: i32 = 9;

/// The cells of a terminal.
///
/// It paints a [`Scene`] and returns the bytes for the difference to what the terminal shows. It never talks to a
/// terminal itself, so it can also be used for one at the other end of a connection. [`run`](crate::run) does the rest.
pub struct Screen {
    capabilities: Capabilities,
    /// What should be there.
    back: Grid,
    /// What is there, with the colors that the terminal has.
    front: Grid,
    clusters: Names,
    links: Names,
    pictures: Pictures,
    /// The color behind everything.
    page: u32,
    /// What the program wants behind everything, and what is there for it.
    surface: Option<u32>,
    empty: u32,
    /// The cells of what has the focus, and those around it.
    focus: IRect,
    /// Cells next to those that are painted, kept for the next time.
    beside: Vec<Cell>,
    /// The columns of each row that may be different.
    dirty: Vec<(i32, i32)>,
    scrolls: Vec<Scroll>,
    cursor: Option<(i32, i32)>,
    /// What the terminal knows of it.
    shown_cursor: Option<(i32, i32)>,
    out: Out,
    /// Rows from where the program started: how many there are now, and how many are needed.
    lines: Option<(i32, i32)>,
    /// Nothing that was painted counts anymore.
    is_stale: bool,
}

impl Screen {
    /// One without any cells. Call [`resize`](Self::resize) next.
    ///
    /// With `in_lines` it takes as many lines as it needs, from the one that the cursor is in. Otherwise it takes the
    /// whole terminal.
    pub fn new(capabilities: Capabilities, in_lines: bool) -> Self {
        let mut screen = Self {
            capabilities: Capabilities::default(),
            back: Grid::default(),
            front: Grid::default(),
            clusters: Names::default(),
            links: Names::default(),
            pictures: Pictures::default(),
            page: OWN,
            surface: None,
            empty: OWN,
            dirty: Vec::new(),
            scrolls: Vec::new(),
            cursor: None,
            shown_cursor: Some((-1, -1)),
            out: Out::new(in_lines),
            lines: in_lines.then_some((0, 0)),
            is_stale: true,
            focus: IRect::default(),
            beside: Vec::new(),
        };
        screen.set_capabilities(capabilities);
        screen
    }

    /// Fonts for the scene: that of the terminal. After [`set_capabilities`](Self::set_capabilities) changed
    /// `joins`, replace them with [`Scene::fonts`] and call [`Scene::fonts_changed`].
    pub fn fonts(&self) -> FontDb {
        FontDb::cells(self.cells())
    }

    /// How the terminal measures letters.
    pub fn cells(&self) -> Cells {
        Cells {
            width: CELL_WIDTH,
            height: CELL_HEIGHT,
            joins: self.capabilities.joins,
        }
    }

    /// What the terminal can do.
    pub fn capabilities(&self) -> &Capabilities {
        &self.capabilities
    }

    /// Changes what the terminal can do. The next [`show`](Self::show) paints everything, whatever its frame says.
    pub fn set_capabilities(&mut self, capabilities: Capabilities) {
        // Placing Kitty's pictures takes colors.
        let graphics = match capabilities.graphics {
            Graphics::Kitty if capabilities.colors < Depth::Indexed => Graphics::None,
            graphics
                if capabilities.colors == Depth::None
                    || self.lines.is_some() && graphics != Graphics::Kitty =>
            {
                Graphics::None
            }
            graphics => graphics,
        };
        let (width, height) = capabilities.cell.unwrap_or((8, 16));
        let cell = (width.min(200) as i32, height.min(400) as i32);
        if self.pictures.kind != graphics || self.pictures.cell != cell {
            self.pictures.shown.clear();
        }
        self.pictures.kind = graphics;
        self.pictures.cell = cell;
        self.capabilities = capabilities;
        self.is_stale = true;
        self.empty = self.find_empty();
    }

    /// The color that the program made its texts for, `0xRRGGBBAA`: `color.surface` of its theme.
    ///
    /// The terminal keeps its own background where that is as dark, or as light. Otherwise everything is filled with the
    /// color, because nobody could read dark text on a dark terminal. Without a call, the terminal's own is there.
    pub fn set_surface(&mut self, color: Option<u32>) {
        if self.surface != color {
            self.surface = color;
            let empty = self.find_empty();
            self.is_stale |= self.empty != empty;
            self.empty = empty;
        }
    }

    fn find_empty(&self) -> u32 {
        let own = self.capabilities.is_dark();
        match self.surface {
            Some(color) if self.capabilities.colors != Depth::None && is_dark(color) != own => {
                color | 0xff
            }
            _ => OWN,
        }
    }

    /// Columns and rows.
    pub fn size(&self) -> (i32, i32) {
        (self.back.width, self.back.height)
    }

    /// Changes the number of columns and rows. Nobody knows what the terminal shows then, so it is cleared with the next
    /// [`flush`](Self::flush).
    pub fn resize(&mut self, columns: i32, rows: i32) {
        if let Some((now, _)) = self.lines {
            // The terminal has broken lines that are too long now, so what was painted takes more of them.
            let width = columns.max(1);
            let used = |y: i32| {
                let row = self.front.row(y, 0, self.front.width);
                let used = row.iter().rposition(|c| *c != Cell::blank(OWN));
                used.map_or(1, |at| at as i32 / width + 1)
            };
            let count = now.min(self.front.height);
            let above: i32 = match self.out.at {
                Some((_, y)) => (0..y.min(count)).map(used).sum(),
                None => (0..count).map(used).sum::<i32>() - 1,
            };
            self.out.bytes.push(b'\r');
            if above > 0 {
                self.out.control(above, b'A');
            }
            self.out.at = Some((0, 0));
        }
        self.back.reset(columns, rows);
        self.is_stale = true;
        self.dirty = vec![(self.back.width, 0); self.back.height as usize];
        self.forget();
    }

    /// Clears everything and paints it again with the next [`flush`](Self::flush), as something else was in the terminal.
    pub fn forget(&mut self) {
        let (width, height) = self.size();
        self.front.reset(width, height);
        self.scrolls.clear();
        self.shown_cursor = Some((-1, -1));
        for picture in &mut self.pictures.shown {
            picture.sent = false;
        }
        self.out.plain();
        if let Some((now, _)) = &mut self.lines {
            *now = 1;
            // Only the cursor says where the lines are.
            if self.out.at.is_some() {
                self.out.go(0, 0);
            }
            self.out.text("\r\x1b[J");
            self.out.at = Some((0, 0));
        } else {
            self.out.at = None;
            self.out.text("\x1b[2J");
        }
        self.touch(self.back.bounds());
    }

    /// Starts again after the terminal belonged to something else. Call [`resize`](Self::resize) next.
    pub(crate) fn restart(&mut self) {
        if let Some((now, _)) = &mut self.lines {
            *now = 0;
            self.out.at = Some((0, 0));
        }
        self.front.reset(0, 0);
    }

    /// Notes that some cells may be different.
    fn touch(&mut self, area: IRect) {
        let area = area.intersect(&self.back.bounds());
        for row in &mut self.dirty[area.top.max(0) as usize..area.bottom.max(area.top) as usize] {
            *row = (row.0.min(area.left), row.1.max(area.right));
        }
    }

    /// Paints what a frame changed.
    pub fn show(&mut self, scene: &Scene, frame: &Frame) {
        self.show_all(&[scene], frame);
    }

    /// The same for scenes that lie over each other, the lowest first. The frame says what has changed in any of them.
    pub fn show_all(&mut self, scenes: &[&Scene], frame: &Frame) {
        let cells = |r: &IRect| IRect {
            left: r.left.div_euclid(8),
            top: r.top.div_euclid(16),
            right: r.right.saturating_add(7).div_euclid(8),
            bottom: r.bottom.saturating_add(15).div_euclid(16),
        };
        let is_stale = std::mem::take(&mut self.is_stale);
        let everything = [IRect {
            left: 0,
            top: 0,
            right: self.back.width * 8,
            bottom: self.back.height * 16,
        }];
        let (moves, damage) = match is_stale {
            true => (&[][..], &everything[..]),
            false => (&frame.moves[..], &frame.damage[..]),
        };
        for m in moves {
            let area = cells(&m.area).intersect(&self.back.bounds());
            let (x, y) = (m.x / 8, m.y / 16);
            self.back.shift(area, x, y);
            if !area.intersect(&self.focus).is_empty() {
                let f = self.focus;
                self.focus = f.union(&IRect {
                    left: f.left + x,
                    top: f.top + y,
                    right: f.right + x,
                    bottom: f.bottom + y,
                });
            }
            self.touch(area);
            if x == 0 && y != 0 && self.lines.is_none() {
                self.scrolls.push(Scroll { area, by: y });
            }
        }
        if damage.is_empty() {
            return;
        }
        let look = self.look();
        for part in damage {
            // What is next to it may join lines with it.
            let mut area = cells(part).grow(1).intersect(&self.back.bounds());
            // How the focus is shown depends on all of what has it.
            if !area.intersect(&self.focus).is_empty() {
                area = area.union(&self.focus).intersect(&self.back.bounds());
                self.focus = IRect::default();
            }
            self.touch(area);
            if area == self.back.bounds() {
                // Maybe nothing fills the window anymore.
                self.page = self.empty;
            }
            let names = [&mut self.clusters, &mut self.links];
            let mut drawer = Drawer::new(
                &mut self.back,
                names,
                &mut self.pictures,
                look,
                &mut self.page,
                &mut self.focus,
            );
            // Wide characters at the edges are painted as a whole. What is next to the area stays as it is.
            let wide = IRect {
                left: area.left - 1,
                right: area.right + 1,
                ..area
            }
            .intersect(&drawer.grid.bounds());
            // One more, because half of a character that is cut there would go away.
            let (first, last) = (
                (wide.left - 1).max(0),
                (wide.right + 1).min(drawer.grid.width),
            );
            self.beside.clear();
            for y in area.top..area.bottom {
                self.beside
                    .extend_from_slice(drawer.grid.row(y, first, area.left));
                self.beside
                    .extend_from_slice(drawer.grid.row(y, area.right, last));
                drawer
                    .grid
                    .row_mut(y, wide.left, wide.right)
                    .fill(Cell::blank(self.empty));
            }
            let px = IRect {
                left: wide.left * 8,
                top: wide.top * 16,
                right: wide.right * 8,
                bottom: wide.bottom * 16,
            };
            for (above, scene) in (0_u32..).zip(scenes) {
                if above > 0 {
                    // It is in front of the others, as a layer of one scene is.
                    drawer.layer(u32::MAX - above);
                }
                scene.paint_cells(&mut drawer, px);
            }
            let mut beside = &self.beside[..];
            for y in area.top..area.bottom {
                for (left, right) in [(first, area.left), (area.right, last)] {
                    let (cells, rest) = beside.split_at((right - left) as usize);
                    drawer.grid.row_mut(y, left, right).copy_from_slice(cells);
                    beside = rest;
                }
            }
            drawer.join_lines(area);
        }
        scenes.iter().for_each(|scene| self.measure(scene));
        self.clean_names();
    }

    fn look(&self) -> Look {
        Look {
            fg: self.capabilities.foreground,
            bg: self.capabilities.background,
            surface: self.surface.unwrap_or_default(),
            depth: self.capabilities.colors,
            joins: self.capabilities.joins,
        }
    }

    /// Finds out how many lines are needed.
    fn measure(&mut self, scene: &Scene) {
        let most = self.back.height;
        if let Some((_, needed)) = &mut self.lines {
            let bottom = |node| {
                let (at, size) = scene.rect(node)?;
                Some(((at.y + size.height) / CELL_HEIGHT).ceil() as i32)
            };
            let tops = scene.children(scene.root()).filter_map(bottom);
            let content = tops.max().unwrap_or(0);
            // Layers can be anywhere below that.
            let is_empty = |y: &i32| {
                let row = self.back.row(*y, 0, self.back.width);
                row.iter()
                    .all(|c| c.text == text::BLANK && c.bg == self.empty)
            };
            let painted = (content.max(0)..most)
                .rev()
                .find(|y| !is_empty(y))
                .map_or(0, |y| y + 1);
            *needed = content.max(painted).clamp(1, most.max(1));
        }
    }

    /// Forgets names that aren't used anymore, when there are too many.
    fn clean_names(&mut self) {
        const MOST: usize = 4096;
        if self.clusters.len() < MOST && self.links.len() < MOST {
            return;
        }
        let (mut clusters, mut links) = (Names::default(), Names::default());
        for cell in self.back.cells.iter_mut().chain(&mut self.front.cells) {
            if cell.text & text::CLUSTER != 0 && cell.text != text::REST {
                let name = self.clusters.get(cell.text & !text::CLUSTER);
                cell.text = text::CLUSTER | clusters.number(name);
            }
            if cell.link != 0 {
                let name = self.links.get(u32::from(cell.link) - 1);
                cell.link = (links.number(name) + 1) as u16;
            }
        }
        (self.clusters, self.links) = (clusters, links);
        // The pen has a number of its own.
        self.out.plain();
    }

    /// Shows a message in the middle instead of the scene.
    pub(crate) fn say(&mut self, lines: &[&str]) {
        let (width, height) = self.size();
        let all = self.back.bounds();
        clear(&mut self.back, all);
        let top = ((height - lines.len() as i32) / 2).max(0);
        for (line, y) in lines.iter().zip(top..height) {
            let left = ((width - line.chars().count() as i32) / 2).max(0);
            for (c, x) in line.chars().zip(left..width) {
                if let Some(cell) = self.back.get_mut(x, y)
                    && c != ' '
                {
                    cell.text = c as u32;
                }
            }
        }
        self.scrolls.clear();
        self.is_stale = true;
        self.touch(all);
        if let Some((_, needed)) = &mut self.lines {
            *needed = (lines.len() as i32).min(height);
        }
    }

    /// Puts the cursor into a cell, or hides it.
    pub fn set_cursor(&mut self, cursor: Option<(i32, i32)>) {
        let (width, height) = self.size();
        self.cursor = cursor.filter(|(x, y)| (0..width).contains(x) && (0..height).contains(y));
    }

    /// The bytes that bring the terminal up to date. Empty if there is nothing to do. They have to be sent at once.
    pub fn flush(&mut self, to: &mut Vec<u8>) {
        let start = to.len();
        let synchronizes = self.capabilities.synchronizes;
        // Something that was left from before, like clearing the screen, belongs to it.
        let had = self.out.bytes.len();
        let was_shown = self.shown_cursor;
        self.grow();
        self.scroll();
        self.send_pictures();
        self.send_rows();
        let is_long = self.out.bytes.len() > LONG;
        if self.out.bytes.len() > had {
            // The cursor would be seen running around.
            if !synchronizes && was_shown.is_some() && is_long {
                self.shown_cursor = Some((-1, -1));
                to.extend_from_slice(b"\x1b[?25l");
            }
            self.out.plain();
        }
        match self.cursor {
            Some((x, y)) => {
                self.out.go(x, y);
                if was_shown.is_none_or(|(x, _)| x < 0) || self.shown_cursor == Some((-1, -1)) {
                    self.out.text("\x1b[?25h");
                }
            }
            None => {
                if was_shown.is_some() {
                    self.out.text("\x1b[?25l");
                }
            }
        }
        self.shown_cursor = self.cursor;
        let bytes = &mut self.out.bytes;
        if synchronizes && is_long {
            to.extend_from_slice(b"\x1b[?2026h");
            to.append(bytes);
            to.extend_from_slice(b"\x1b[?2026l");
        } else if to.len() == start && to.is_empty() {
            std::mem::swap(to, bytes);
        } else {
            to.append(bytes);
        }
    }

    /// Makes room for more lines below the ones that there are, and clears those that aren't needed anymore.
    fn grow(&mut self) {
        let Some((now, needed)) = self.lines else {
            return;
        };
        self.out.at.get_or_insert((0, 0));
        if needed > now {
            self.out.go(0, (now - 1).max(0));
            for _ in now.max(1)..needed {
                // Also scrolls at the end of the screen.
                self.out.text("\r\n");
            }
            self.out.at = Some((0, needed - 1));
        }
        self.lines = Some((needed.max(1), needed));
        if needed < now {
            self.out.go(0, needed);
            self.out.plain();
            self.out.text("\x1b[J");
            let width = self.front.width;
            for y in needed..now.min(self.front.height) {
                self.front.row_mut(y, 0, width).fill(Cell::blank(OWN));
                // When they are needed again, all of them has to be sent.
                self.dirty[y as usize] = (0, width);
            }
        }
    }

    /// Goes behind everything, for whatever comes next in the terminal.
    pub fn leave(&mut self, to: &mut Vec<u8>) {
        self.out.plain();
        if self.pictures.kind == Graphics::Kitty && self.lines.is_none() {
            // What stays in lines needs them.
            self.drop_pictures();
        }
        if let Some((now, _)) = self.lines {
            self.out.go(0, (now - 1).max(0));
            self.out.text("\r\n");
        }
        self.out.at = None;
        self.shown_cursor = Some((-1, -1));
        to.append(&mut self.out.bytes);
    }

    /// Everything as plain text, as a file wants it.
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for y in 0..self.back.height {
            for cell in self.back.row(y, 0, self.back.width) {
                match cell.text {
                    text::REST => {}
                    text::BLANK => out.push(' '),
                    t if text::is_picture(t) => out.push(' '),
                    t if t & text::CLUSTER != 0 => {
                        out.push_str(self.clusters.get(t & !text::CLUSTER))
                    }
                    t => out.extend(char::from_u32(t)),
                }
            }
            out.truncate(out.trim_end_matches(' ').len());
            out.push('\n');
        }
        out.truncate(out.trim_end().len());
        if !out.is_empty() {
            out.push('\n');
        }
        out
    }

    fn send_rows(&mut self) {
        let look = self.look();
        let rows = match self.lines {
            Some((_, needed)) => needed.min(self.back.height),
            None => self.back.height,
        };
        let mut pictures = Vec::new();
        for y in 0..rows {
            let (left, right) = self.dirty[y as usize];
            if left < right {
                self.send_row(y, left, right, &look, &mut pictures);
            }
        }
        // What is below that is sent when it is needed.
        for row in &mut self.dirty[..rows as usize] {
            *row = (self.back.width, 0);
        }
        self.place_pictures(&pictures);
    }

    /// Sends the cells of a row that are different.
    fn send_row(
        &mut self,
        y: i32,
        left: i32,
        right: i32,
        look: &Look,
        pictures: &mut Vec<(u8, IRect)>,
    ) {
        let width = self.back.width;
        let page = self.page;
        let erases = self.capabilities.erases_in_color;
        // Where nothing but the same blank cells are left.
        let row = self.back.row(y, 0, width);
        let last = reduce(&row[width as usize - 1], look, page);
        let can_erase = last.text == text::BLANK
            && last.attrs == 0
            && last.link == 0
            && (last.bg == OWN || erases);
        let tail = match can_erase {
            true => {
                let same = |c: &Cell| c.text == text::BLANK && reduce(c, look, page) == last;
                row.iter()
                    .rposition(|c| !same(c))
                    .map_or(0, |at| at as i32 + 1)
            }
            false => width,
        };
        let mut x = left;
        // Unchanged cells that were passed since the last change.
        let mut passed = i32::MAX;
        while x < right {
            let mut cell = reduce(&self.back.row(y, x, x + 1)[0], look, page);
            let is_rest = cell.text == text::REST && self.back.is_wide(x - 1, y);
            let shown = self.front.row(y, x, x + 1)[0];
            // The second half of a character looks like the first one, whatever is behind it.
            if cell == shown || is_rest && shown.text == text::REST {
                x += 1;
                passed = passed.saturating_add(1);
                continue;
            }
            if is_rest {
                x -= 1;
                cell = reduce(&self.back.row(y, x, x + 1)[0], look, page);
            }
            if x >= tail && width - x >= 3 {
                self.go_on(x, y, passed, look);
                self.out.look(&last, |_| String::new());
                self.out.text("\x1b[K");
                self.front.row_mut(y, x, width).fill(last);
                return;
            }
            let count = self.repeated(x, y, right, &cell, look);
            self.go_on(x, y, passed, look);
            passed = 0;
            x += self.send_cell(x, y, count, cell, pictures);
        }
    }

    /// How many cells from this one on are the same, but not in the terminal yet.
    fn repeated(&self, x: i32, y: i32, right: i32, cell: &Cell, look: &Look) -> i32 {
        let is_letter = cell.text < text::PICTURE
            && self.back.get(x + 1, y).is_some_and(|c| c.text == cell.text);
        if !is_letter {
            return 1;
        }
        let row = self.back.row(y, x, right);
        let same = |c: &&Cell| c.text == cell.text && reduce(c, look, self.page) == *cell;
        row.iter().take_while(same).count() as i32
    }

    /// Moves the cursor to a cell, or sends what is between it and that again.
    fn go_on(&mut self, x: i32, y: i32, passed: i32, look: &Look) {
        if (1..=GAP).contains(&passed) && self.out.at == Some((x - passed, y)) {
            let row = self.back.row(y, x - passed, x);
            let simple = |c: &Cell| {
                let c = reduce(c, look, self.page);
                (c.text == text::BLANK || (0x21..0x7f).contains(&c.text)) && self.out.has_look(&c)
            };
            if row.iter().all(simple) {
                for cell in row {
                    self.out.bytes.push(match cell.text {
                        text::BLANK => b' ',
                        c => c as u8,
                    });
                }
                self.out.at = Some((x, y));
                return;
            }
        }
        self.out.go(x, y);
    }

    /// Sends a cell, or `count` equal ones. Returns how many cells that were.
    fn send_cell(
        &mut self,
        x: i32,
        y: i32,
        count: i32,
        cell: Cell,
        pictures: &mut Vec<(u8, IRect)>,
    ) -> i32 {
        let width = self.back.width;
        let links = &self.links;
        if text::is_picture(cell.text) {
            self.send_part(x, y, &cell, pictures);
            self.front.row_mut(y, x, x + 1)[0] = cell;
            return 1;
        }
        self.out
            .look(&cell, |n| links.get(u32::from(n) - 1).to_owned());
        let columns = if self.back.is_wide(x, y) { 2 } else { 1 };
        let mut sent = columns;
        let mut is_certain = true;
        match cell.text {
            text::BLANK
                if count > MANY
                    && cell.attrs == 0
                    && (cell.bg == OWN || self.capabilities.erases_in_color) =>
            {
                // Tmux clears the last one again when the second half of a character that was there is written over.
                let end = self.front.get(x + count, y);
                let is_cut = end.is_some_and(|c| c.text == text::REST);
                sent = count - i32::from(is_cut);
                self.out.control(sent, b'X');
                // The cursor stays.
                self.front.row_mut(y, x, x + sent).fill(cell);
                return sent;
            }
            text::BLANK => self.out.bytes.push(b' '),
            // Its first half is gone.
            text::REST => self.out.bytes.push(b' '),
            c if c & text::CLUSTER != 0 => {
                let letters = self.clusters.get(c & !text::CLUSTER);
                // While lines don't wrap, tmux takes the last column for the one after the letter that is there, and puts
                // marks on the letter before.
                let wraps = x + columns >= width && letters.chars().skip(1).all(is_mark);
                if wraps {
                    self.out.text("\x1b[?7h");
                }
                self.out.text(letters);
                if wraps {
                    self.out.text("\x1b[?7l");
                }
                is_certain = false;
            }
            c => {
                let c = char::from_u32(c).unwrap_or('\u{FFFD}');
                let c = if self.capabilities.is_basic {
                    basic(c)
                } else {
                    c
                };
                self.out.text(c.encode_utf8(&mut [0; 4]));
                is_certain = has_certain_width(c);
            }
        }
        if count > 1 && columns == 1 && is_certain {
            let bytes = if cell.text < 0x80 { 1 } else { 3 };
            if self.capabilities.repeats && (count - 1) * bytes > 5 {
                self.out.text("\x1b[");
                self.out.number(count as u32 - 1);
                self.out.bytes.push(b'b');
                sent = count;
            }
        }
        let row = self.front.row_mut(y, x, x + sent);
        if columns == 2 {
            row[0] = cell;
            row[1] = Cell {
                text: text::REST,
                ..cell
            };
        } else {
            row.fill(cell);
        }
        // In the last column terminals don't agree where the cursor is.
        let is_last = x + sent >= width;
        self.out.at = (is_certain && !is_last).then_some((x + sent, y));
        if self.out.is_relative && self.out.at.is_none() {
            // It is certainly in this row.
            self.out.bytes.push(b'\r');
            self.out.at = Some((0, y));
        }
        sent
    }
}

fn clear(grid: &mut Grid, area: IRect) {
    for y in area.top..area.bottom {
        grid.cut(y, area.left, area.right);
        grid.row_mut(y, area.left, area.right)
            .fill(Cell::blank(OWN));
    }
}

/// Whether all terminals agree how wide a character is.
fn has_certain_width(c: char) -> bool {
    matches!(c as u32,
        0x20..=0x7e | 0xa0..=0xac | 0xae..0x300 | 0x370..0x483 | 0x48A..0x530 | 0x2010..0x2027 | 0x2500..0x25A0
        | 0x2800..0x2900 | 0x3041..0x3097 | 0x30A1..0x3100 | 0x4E00..0xA000 | 0xAC00..0xD7A4)
}

/// Whether a character has no cell of its own in any terminal. Of the rest, some terminals would put it into the next line.
fn is_mark(c: char) -> bool {
    matches!(c as u32,
        0x300..0x370 | 0x483..0x488 | 0x591..0x5BE | 0x64B..0x660 | 0x670 | 0x93C | 0x941..0x949 | 0x94D | 0xE31
        | 0xE34..0xE3B | 0xE47..0xE4F | 0x1DC0..0x1DF6 | 0x20D0..0x20F1 | 0x3099 | 0x309A | 0xFE0E | 0xFE0F | 0xFE20..0xFE27)
}

/// The nearest character that the console of Linux has.
fn basic(c: char) -> char {
    match c {
        '╭' => '┌',
        '╮' => '┐',
        '╯' => '┘',
        '╰' => '└',
        '╌' | '┈' | '╴' | '╶' | '╸' | '╺' | '━' | '╍' | '┉' | '−' => '─',
        '╎' | '┊' | '▏' | '▕' | '┃' | '╏' | '┋' | '‖' => '│',
        '▎' | '▍' | '▋' | '▘' | '▖' => '▌',
        '▊' | '▉' | '▆' | '▇' | '▛' | '▜' | '▙' | '▟' => '█',
        '▁' | '▂' | '▃' | '▅' => '▄',
        '▝' | '▗' => '▐',
        '✓' => '√',
        '✗' | '×' | '☒' => 'x',
        '▪' | '●' | '◉' | '⚙' | '◆' | '✦' => '■',
        '○' | '◌' | '◎' | '◷' => 'o',
        '□' | '▢' | '▯' | '☐' => '·',
        '▸' => '►',
        '◂' => '◄',
        '▾' => '▼',
        '▴' => '▲',
        '…' => '.',
        '“' | '”' => '"',
        '‘' | '’' => '\'',
        '–' | '—' => '-',
        '\u{2800}'..='\u{28FF}' => '·',
        c => c,
    }
}
