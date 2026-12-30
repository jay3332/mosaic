# Into a program with Qt

You have a program with Qt Widgets in C++, and want one part of it in Mosaic. This page puts a component in as a `QWidget`, gives it values, hears its events, and ships it.

> **What exists today.** `mosaic build --lib` makes a library for C from a component, for the system that you are on: Linux, macOS or Windows. There is no finished widget for Qt. The library paints into memory and takes the mouse and the keys from you, and the class below does this for all components, with input methods and screen readers. Read [what is missing](#what-is-missing) before you decide.

The example is `Review`: the title of a book, and stars to give. Your program says which book it is and how many stars it has, and hears how many somebody gives.

## The component

Make a folder `mosaic` in your project, with a `mosaic.toml`:

```toml mosaic.toml
name = "books"
version = "1.0.0"
```

The component is in `mosaic/src/main.mos`. It knows nothing of Qt, and needs no `app`:

```mosaic src/main.mos
//! What people think of a book.

import std.ui.{Rating}

/// The title of a book, and stars to give.
export component Review {
  property title: string
  property stars: int = 0
  event rate(stars: int)

  Column(pad: space.lg, gap: space.sm, background: color.surface) {
    Text(title, font: font.label)
    Rating(label: "Your rating", value: stars, on change(value) => rate(value))
  }
}
```

![The title "Emma", and below it five stars, four of them filled](into-qt.png)

To work on the component you don't need your program. In the folder `mosaic`, this shows it and follows each change that you save:

```sh
mosaic run Review --props '{"title": "Emma", "stars": 4}'
```

For libraries, the command `mosaic` has to come from its source, with [Rust](https://rustup.rs) and a C compiler. The first build takes some minutes, the next ones seconds:

```sh
cargo install --git https://github.com/jay3332/mosaic mosaic_cli
mosaic build mosaic --lib
```

In `mosaic/dist/lib` is now a library that the system loads (`libbooks.so`, `libbooks.dylib` or `books.dll`), one that becomes a part of a program, `licenses.txt`, and `books.h`. The header has these functions for `Review`, and explains the ones that every library has:

```c
review *review_new(void);
void review_free(review *view);
mosaic_view *review_view(review *view);
bool review_set_title(review *view, const char *title);
bool review_set_stars(review *view, int32_t stars);
void review_on_rate(review *view, void (*call)(void *context, int32_t stars), void *context);
```

## The widget

`mosaic_view.h` and `mosaic_view.cpp` show any component. You need them once:

```cpp qt/mosaic_view.h
#pragma once
#include <QWidget>

struct mosaic_view;

/// Shows an instance of a component from a library of Mosaic.
class MosaicView : public QWidget {
  Q_OBJECT
public:
  explicit MosaicView(mosaic_view *view, QWidget *parent = nullptr);
  ~MosaicView() override;
  /// As large as the component would like to be.
  QSize sizeHint() const override;
  QVariant inputMethodQuery(Qt::InputMethodQuery query) const override;
  /// Brings the picture up to date, and gives the ms until it wants that again.
  double follow();
  /// To be called after something was set.
  static void soon();
  /// Null once the widget goes.
  mosaic_view *instance() const { return view; }

  /// Mosaic counts the characters of a text, and Qt the units of UTF-16, of which an emoji has two.
  static int units(const QString &text, int characters);
  static int characters(const QString &text, int units);

signals:
  /// The picture is up to date, or the instance is gone.
  void followed();

protected:
  bool focusNextPrevChild(bool next) override;
  void paintEvent(QPaintEvent *) override;
  void mousePressEvent(QMouseEvent *event) override;
  void mouseReleaseEvent(QMouseEvent *event) override;
  void mouseMoveEvent(QMouseEvent *event) override;
  void leaveEvent(QEvent *) override;
  void wheelEvent(QWheelEvent *event) override;
  void keyPressEvent(QKeyEvent *event) override;
  void inputMethodEvent(QInputMethodEvent *event) override;
  void focusInEvent(QFocusEvent *event) override;
  void focusOutEvent(QFocusEvent *event) override;
  void resizeEvent(QResizeEvent *) override;
  void showEvent(QShowEvent *) override;
  void hideEvent(QHideEvent *) override;

private:
  void draw(QSize size);
  void point(QMouseEvent *event, int action);
  mosaic_view *view;
  QSize size_then, natural;
  qreal scale_then = 0;
  /// What an input method was told last, and whether it is in the middle of something.
  QVariantList field_then;
  bool is_composing = false;
};
```

```cpp qt/mosaic_view.cpp
#include "mosaic_view.h"

#include <QtGui>
#include <QtWidgets>
#include <algorithm>
#include <cmath>

#include "books.h" // the header of your library

namespace {

/// All instances are one program with one clock, so they have one timer.
class Loop : public QObject {
public:
  static Loop &here() {
    static auto *loop = new Loop;
    return *loop;
  }
  void soon() { timer.start(0); }
  QList<MosaicView *> views;

private:
  Loop() : QObject(qApp) {
    timer.setSingleShot(true);
    connect(&timer, &QTimer::timeout, this, &Loop::follow);
    // Comes from any thread, such as when a server has answered.
    mosaic_on_wake([](void *) { QMetaObject::invokeMethod(&here(), [] { here().soon(); }, Qt::QueuedConnection); }, nullptr);
    mosaic_on_ask([](void *, const char *what, const char *text) {
      if (!qstrcmp(what, "open")) QDesktopServices::openUrl(QUrl(QString::fromUtf8(text)));
      if (!qstrcmp(what, "copy")) QGuiApplication::clipboard()->setText(QString::fromUtf8(text));
    }, nullptr);
    look();
  }
  /// Light or dark, and the direction of writing, as the program has them.
  void look() {
    const bool dark = qApp->palette().color(QPalette::Window).lightness() < 128;
    mosaic_set_appearance(dark, false, qApp->isRightToLeft());
  }
  void follow() {
    look();
    double wait = mosaic_update();
    for (qsizetype i = 0; i < views.size(); i++) wait = std::min(wait, views[i]->follow());
    // While something moves, a picture every 8 ms is enough.
    if (std::isfinite(wait)) timer.start(int(std::clamp(wait, 8.0, 1e9)));
  }
  QTimer timer;
};

int held(Qt::KeyboardModifiers keys) {
#ifdef Q_OS_MACOS // Qt calls the command key "control" there
  const auto control = Qt::MetaModifier, meta = Qt::ControlModifier;
#else
  const auto control = Qt::ControlModifier, meta = Qt::MetaModifier;
#endif
  return (keys & Qt::ShiftModifier ? MOSAIC_SHIFT : 0) | (keys & control ? MOSAIC_CONTROL : 0) |
         (keys & Qt::AltModifier ? MOSAIC_ALT : 0) | (keys & meta ? MOSAIC_META : 0);
}

/// Such as "control+shift+z" or "page_up".
QByteArray name_of(const QKeyEvent *event) {
  static const QHash<int, QByteArray> named = {
      {Qt::Key_Return, "enter"},   {Qt::Key_Enter, "enter"},     {Qt::Key_Space, "space"},   {Qt::Key_Escape, "escape"},
      {Qt::Key_Delete, "delete"},  {Qt::Key_Up, "up"},           {Qt::Key_Down, "down"},     {Qt::Key_Left, "left"},
      {Qt::Key_Right, "right"},    {Qt::Key_Home, "home"},       {Qt::Key_End, "end"},       {Qt::Key_PageUp, "page_up"},
      {Qt::Key_PageDown, "page_down"}, {Qt::Key_Backspace, "backspace"},
      {Qt::Key_Insert, "insert"},  {Qt::Key_Menu, "menu"}};
  QByteArray key = named.value(event->key());
  if (event->key() >= Qt::Key_F1 && event->key() <= Qt::Key_F12) key = "f" + QByteArray::number(event->key() - Qt::Key_F1 + 1);
  if (key.isEmpty() && event->key() < Qt::Key_Escape) key = QString(QChar(event->key())).toLower().toUtf8();
  if (key.isEmpty()) return key;
  const int keys = held(event->modifiers());
  if (keys & MOSAIC_SHIFT) key.prepend("shift+");
  if (keys & MOSAIC_CONTROL) key.prepend("control+");
  if (keys & MOSAIC_ALT) key.prepend("alt+");
  if (keys & MOSAIC_META) key.prepend("meta+");
  return key;
}

Qt::CursorShape shape_of(const QByteArray &name) {
  static const QHash<QByteArray, Qt::CursorShape> named = {
      {"pointer", Qt::PointingHandCursor},       {"text", Qt::IBeamCursor},
      {"grab", Qt::OpenHandCursor},              {"grabbing", Qt::ClosedHandCursor},
      {"crosshair", Qt::CrossCursor},            {"move", Qt::SizeAllCursor},
      {"resize_horizontal", Qt::SizeHorCursor},  {"resize_vertical", Qt::SizeVerCursor},
      {"resize_diagonal_up", Qt::SizeBDiagCursor}, {"resize_diagonal_down", Qt::SizeFDiagCursor},
      {"not_allowed", Qt::ForbiddenCursor},      {"wait", Qt::WaitCursor},
      {"hidden", Qt::BlankCursor}};
  return named.value(name, Qt::ArrowCursor);
}

Qt::InputMethodHints hints_of(const QByteArray &kind) {
  if (kind == "password" || kind == "new_password") return Qt::ImhHiddenText | Qt::ImhSensitiveData | Qt::ImhNoPredictiveText;
  if (kind == "email") return Qt::ImhEmailCharactersOnly;
  if (kind == "url") return Qt::ImhUrlCharactersOnly;
  if (kind == "phone") return Qt::ImhDialableCharactersOnly;
  if (kind == "number" || kind == "decimal") return Qt::ImhFormattedNumbersOnly;
  return Qt::ImhNone;
}

} // namespace

MosaicView::MosaicView(mosaic_view *view, QWidget *parent) : QWidget(parent), view(view) {
  setFocusPolicy(Qt::StrongFocus);
  setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Minimum); // never lower than sizeHint()
  setMouseTracking(true);
  setAttribute(Qt::WA_InputMethodEnabled);
  Loop::here().views.append(this);
  soon();
}

MosaicView::~MosaicView() {
  Loop::here().views.removeOne(this);
  view = nullptr;
  emit followed();
}

void MosaicView::soon() { Loop::here().soon(); }

void MosaicView::draw(QSize size) {
  if (size_then != size || scale_then != devicePixelRatioF()) {
    size_then = size, scale_then = devicePixelRatioF();
    mosaic_resize(view, size.width(), size.height(), scale_then);
  }
  if (mosaic_frame(view)) update();
  float width = 0, height = 0;
  mosaic_natural(view, &width, &height);
  natural = QSize(qCeil(width), qCeil(height));
}

double MosaicView::follow() {
  const QSize before = natural;
  draw(size());
  if (natural != before) updateGeometry();
  const Qt::CursorShape shape = shape_of(mosaic_cursor(view));
  if (cursor().shape() != shape) setCursor(shape);
  QVariantList field;
  for (const auto query : {Qt::ImEnabled, Qt::ImCursorRectangle, Qt::ImSurroundingText, Qt::ImCursorPosition, Qt::ImAnchorPosition, Qt::ImHints})
    field << inputMethodQuery(query);
  if (field != field_then) field_then = field, updateMicroFocus();
  emit followed();
  return mosaic_next_frame(view);
}

QSize MosaicView::sizeHint() const {
  if (natural.isEmpty()) {
    // Nothing is known before the first picture. The second one has the height for the width that it would like.
    auto *here = const_cast<MosaicView *>(this);
    here->draw(size());
    if (!natural.isEmpty()) here->draw(natural);
    soon();
  }
  return natural.isEmpty() ? QWidget::sizeHint() : natural;
}

void MosaicView::paintEvent(QPaintEvent *) {
  uint32_t width = 0, height = 0;
  const uint8_t *pixels = mosaic_pixels(view, &width, &height);
  if (!pixels) return;
  QImage picture(pixels, width, height, width * 4, QImage::Format_RGBA8888_Premultiplied);
  picture.setDevicePixelRatio(scale_then);
  QPainter(this).drawImage(0, 0, picture);
}

void MosaicView::point(QMouseEvent *event, int action) {
  const QPointF at = event->position();
  const int button = event->button() == Qt::RightButton    ? MOSAIC_SECONDARY
                     : event->button() == Qt::MiddleButton ? MOSAIC_MIDDLE
                                                           : MOSAIC_PRIMARY;
  mosaic_pointer(view, action, at.x(), at.y(), MOSAIC_MOUSE, 0, button, held(event->modifiers()));
  soon();
}
void MosaicView::mousePressEvent(QMouseEvent *event) {
  if (is_composing) QGuiApplication::inputMethod()->commit();
  point(event, MOSAIC_DOWN);
}
void MosaicView::mouseReleaseEvent(QMouseEvent *event) { point(event, MOSAIC_UP); }
void MosaicView::mouseMoveEvent(QMouseEvent *event) { point(event, MOSAIC_MOVE); }
void MosaicView::leaveEvent(QEvent *) {
  mosaic_pointer(view, MOSAIC_LEAVE, 0, 0, MOSAIC_MOUSE, 0, MOSAIC_PRIMARY, 0);
  soon();
}

void MosaicView::wheelEvent(QWheelEvent *event) {
  // One step of a wheel is 120, and scrolls three lines.
  const QPointF by = event->hasPixelDelta() ? QPointF(event->pixelDelta()) : QPointF(event->angleDelta()) * 0.4;
  const QPointF at = event->position();
  event->setAccepted(mosaic_scroll(view, at.x(), at.y(), -by.x(), -by.y(), held(event->modifiers())));
  soon();
}

void MosaicView::keyPressEvent(QKeyEvent *event) {
  mosaic_set_clipboard(QGuiApplication::clipboard()->text().toUtf8().constData());
  const QByteArray key = name_of(event);
  bool used = !key.isEmpty() && mosaic_key(view, key.constData());
  const QString text = event->text();
  const bool is_command = event->modifiers() & Qt::ControlModifier && !(event->modifiers() & Qt::AltModifier);
  if (!used && !text.isEmpty() && text[0].isPrint() && !is_command) used = mosaic_type(view, text.toUtf8().constData());
  soon();
  if (!used) QWidget::keyPressEvent(event);
}

int MosaicView::units(const QString &text, int characters) {
  int at = 0;
  for (; characters > 0 && at < text.size(); characters--) at += text[at].isHighSurrogate() ? 2 : 1;
  return at;
}
int MosaicView::characters(const QString &text, int units) { return int(text.left(std::max(units, 0)).toUcs4().size()); }

QVariant MosaicView::inputMethodQuery(Qt::InputMethodQuery query) const {
  mosaic_field field;
  const bool is_typing = mosaic_text_field(view, &field);
  if (query == Qt::ImEnabled) return is_typing;
  if (!is_typing) return QWidget::inputMethodQuery(query);
  const QString text = QString::fromUtf8(field.text);
  const int from = units(text, int(field.from)), to = units(text, int(field.to));
  switch (query) {
  case Qt::ImCursorRectangle: return QRectF(field.x, field.y, field.width, field.height);
  case Qt::ImSurroundingText: return text;
  case Qt::ImCursorPosition: return to;
  case Qt::ImAnchorPosition: return from;
  case Qt::ImCurrentSelection: return text.mid(std::min(from, to), qAbs(to - from));
  case Qt::ImHints: return int(hints_of(field.kind) | (field.multiline ? Qt::ImhMultiLine : Qt::ImhNone));
  default: return QWidget::inputMethodQuery(query);
  }
}

void MosaicView::inputMethodEvent(QInputMethodEvent *event) {
  mosaic_field field;
  if (!mosaic_text_field(view, &field)) return event->ignore();
  QString text = QString::fromUtf8(field.text);
  const QByteArray done = event->commitString().toUtf8();
  if (event->replacementLength() > 0) {
    // The place is told from the caret.
    const int at = units(text, int(field.to)) + event->replacementStart();
    mosaic_replace(view, characters(text, at), characters(text, at + event->replacementLength()), done.constData());
  } else if (!done.isEmpty()) {
    mosaic_type(view, done.constData());
  }
  const QString open = event->preeditString();
  int caret = characters(open, int(open.size()));
  for (const QInputMethodEvent::Attribute &part : event->attributes()) {
    if (part.type == QInputMethodEvent::Cursor) caret = characters(open, part.start);
    if (part.type != QInputMethodEvent::Selection) continue;
    // It counts in the text with what has just been written.
    mosaic_compose(view, "", 0, 0);
    follow();
    if (mosaic_text_field(view, &field)) text = QString::fromUtf8(field.text);
    mosaic_select(view, characters(text, part.start), characters(text, part.start + part.length));
  }
  mosaic_compose(view, open.toUtf8().constData(), caret, caret);
  is_composing = !open.isEmpty();
  // It may ask right away what is in the field now.
  follow();
  soon();
}

bool MosaicView::focusNextPrevChild(bool next) {
  // First through the component, then to the next widget. If there is none, from the other end again.
  const char *key = next ? "tab" : "shift+tab";
  const bool is_used = mosaic_key(view, key) || QWidget::focusNextPrevChild(next) || mosaic_key(view, key);
  soon();
  return is_used;
}

void MosaicView::focusInEvent(QFocusEvent *event) {
  mosaic_focus(view, true);
  if (event->reason() == Qt::TabFocusReason || event->reason() == Qt::BacktabFocusReason) {
    const char *key = event->reason() == Qt::TabFocusReason ? "tab" : "shift+tab";
    // After a click somewhere else, the last view with the focus still has it. Tab comes in at an end all the same.
    mosaic_blur(view);
    mosaic_key(view, key);
  }
  follow();
  soon();
}
void MosaicView::focusOutEvent(QFocusEvent *) { mosaic_focus(view, false), soon(); }
void MosaicView::resizeEvent(QResizeEvent *) { soon(); }
void MosaicView::showEvent(QShowEvent *) { mosaic_visible(view, true), soon(); }
void MosaicView::hideEvent(QHideEvent *) { mosaic_visible(view, false), soon(); }
```

`review_widget.h` is the component, as your program sees it. Another one looks the same:

```cpp qt/review_widget.h
#pragma once
#include "books.h"
#include "mosaic_view.h"

class ReviewWidget : public MosaicView {
  Q_OBJECT
public:
  explicit ReviewWidget(QWidget *parent = nullptr) : ReviewWidget(review_new(), parent) {}
  ~ReviewWidget() override { review_free(it); }

  void setTitle(const QString &title) { review_set_title(it, title.toUtf8().constData()), soon(); }
  void setStars(int stars) { review_set_stars(it, stars), soon(); }

signals:
  void rated(int stars);

private:
  ReviewWidget(review *made, QWidget *parent) : MosaicView(review_view(made), parent), it(made) {
    const auto rate = [](void *self, int32_t stars) {
      auto *here = static_cast<ReviewWidget *>(self);
      // Later, because the library does nothing else during this call: a dialog that opens now would stop all instances.
      QMetaObject::invokeMethod(here, [=] { emit here->rated(stars); }, Qt::QueuedConnection);
    };
    review_on_rate(it, rate, this);
  }
  review *it;
};
```

And you use it as any other widget:

```cpp
auto *review = new ReviewWidget(this);
review->setTitle(book.title);
review->setStars(book.stars);
layout->addWidget(review);
connect(review, &ReviewWidget::rated, this, [=](int stars) { review->setStars(stars); });
```

- **Values go in** through one function for each property. What is set waits, so several in a row are one change. A function gives `false`, and the old value stays, if the value can't be one of the property. The component is there as soon as all properties without a default have a value.
- **Events come out** through a function that the library calls. The class sends the signal right after that, so you can do everything in a slot, also open a dialog.
- **The stars belong to your program.** `Review` shows what it is given, so a press shows nothing until `setStars` was called. If you want it otherwise, give the component a `state`.
- **What can cross** are numbers, `bool`, texts, dimensions, colors, enums and structs. An optional number, `bool`, enum or struct is a pointer, and null is `none`. Lists can have numbers, texts, enums and structs in them, and are a pointer and a count: a list of books is `review_set_books(it, books, count)`. For anything else, such as a list in a struct, take a `string` with JSON as the property, and read it with `json.decode` in the component. A build with another type says which one it is.
- **Everything is on one thread**, the one of the interface.
- **Its size** is `sizeHint()`: as wide as the component is when no line wraps, and as high as it is at the width that it has now. For a component with long texts, say how wide it may be with `setMaximumWidth`. No layout makes it lower than that. If yours scrolls, allow it: `setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Expanding)`.
- **Tab** goes through everything in the component, and then to the next widget. If there is nothing to use in yours, take it out of that order with `setFocusPolicy(Qt::NoFocus)`.
- `background: color.surface` makes the widget opaque. Without it, what is behind the widget shows through.

## Screen readers

`mosaic_access.cpp` tells them what is in each `MosaicView`: names, values and states, what has the focus, and what can be done. It needs nothing but a place among the files of your program. Without it, screen readers find an empty widget.

```cpp qt/mosaic_access.cpp
// Tells screen readers what is in each MosaicView. It works by being a part of the program: nothing has to be called.
#include <QtGui>
#include <QtWidgets>
#include <algorithm>

#include "books.h" // the header of your library
#include "mosaic_view.h"

namespace {

QAccessible::Role role_of(const QByteArray &name) {
  using Q = QAccessible;
  static const QHash<QByteArray, Q::Role> named = {
      {"button", Q::Button},         {"link", Q::Link},           {"heading", Q::Heading},        {"text", Q::StaticText},
      {"image", Q::Graphic},         {"checkbox", Q::CheckBox},   {"switch", Q::CheckBox},        {"radio", Q::RadioButton},
      {"slider", Q::Slider},         {"stepper", Q::SpinBox},     {"progress", Q::ProgressBar},   {"combo_box", Q::ComboBox},
      {"list_box", Q::List},         {"option", Q::ListItem},     {"list", Q::List},              {"list_item", Q::ListItem},
      {"tree", Q::Tree},             {"tree_item", Q::TreeItem},  {"table", Q::Table},            {"table_row", Q::Row},
      {"cell", Q::Cell},             {"column_header", Q::ColumnHeader}, {"tab_list", Q::PageTabList}, {"tab", Q::PageTab},
      {"tab_panel", Q::PropertyPage}, {"menu", Q::PopupMenu},     {"menu_bar", Q::MenuBar},       {"menu_item", Q::MenuItem},
      {"dialog", Q::Dialog},         {"alert_dialog", Q::Dialog}, {"alert", Q::AlertMessage},     {"status", Q::Notification},
      {"tooltip", Q::ToolTip},       {"toolbar", Q::ToolBar},     {"form", Q::Form},              {"separator", Q::Separator},
      {"text_field", Q::EditableText}, {"search_field", Q::EditableText}};
  return named.value(name, Q::Grouping);
}

void send(QAccessibleEvent &&event) { QAccessible::updateAccessibility(&event); }

class Item;

/// The widget, and in it the items of the component.
class Shown : public QAccessibleWidget {
public:
  explicit Shown(MosaicView *view) : QAccessibleWidget(view), view(view) {
    // Until somebody asks, the tree isn't made.
    following = QObject::connect(view, &MosaicView::followed, [this] {
      if (is_read || QAccessible::isActive()) read(true);
    });
  }
  ~Shown() override {
    QObject::disconnect(following);
    for (const QAccessible::Id id : std::as_const(ids)) QAccessible::deleteAccessibleInterface(id);
  }

  int childCount() const override;
  QAccessibleInterface *child(int at) const override;
  int indexOfChild(const QAccessibleInterface *child) const override;
  QAccessibleInterface *childAt(int x, int y) const override;
  QAccessibleInterface *focusChild() const override;
  QAccessible::Role role() const override;
  QString text(QAccessible::Text what) const override;

  /// Does one of the actions of Mosaic. Afterwards the item can be gone.
  void assist(uint64_t item, int action, const QString &text = {});
  void select(uint64_t item, int from, int to);

  MosaicView *view;
  Item *root = nullptr, *focused = nullptr;

private:
  void read(bool tells);
  Item *asked() const {
    if (!is_read) const_cast<Shown *>(this)->read(false);
    return root;
  }
  QMetaObject::Connection following;
  QHash<uint64_t, Item *> items;
  QHash<uint64_t, QAccessible::Id> ids;
  uint64_t focus = 0;
  Item *told_focus = nullptr;
  bool is_read = false;
};

/// What is said about an item. The texts in `is` are only there while the tree is read, so these are copies.
struct Said {
  mosaic_item is{};
  QByteArray role;
  QString label, value, hint;
};

class Item final : public QAccessibleInterface,
                   public QAccessibleActionInterface,
                   public QAccessibleValueInterface,
                   public QAccessibleTextInterface,
                   public QAccessibleEditableTextInterface {
public:
  explicit Item(Shown *shown) : shown(shown) {}

  void take(const mosaic_item &from, Item *around) {
    was = now;
    now = {from, from.role, QString::fromUtf8(from.label), QString::fromUtf8(from.value), QString::fromUtf8(from.hint)};
    if (now.label.isEmpty()) now.label = QString::fromUtf8(from.placeholder);
    children.clear();
    up = around;
    if (up) up->children << this;
  }
  void tell(bool is_new);
  bool is_field() const { return now.role.endsWith("_field"); }
  QRect placed(float x, float y, float width, float height) const {
    const QRect in = QRectF(x, y, width, height).toAlignedRect();
    return QRect(shown->view->mapToGlobal(in.topLeft()), in.size());
  }

  bool isValid() const override { return true; }
  QObject *object() const override { return nullptr; }
  QWindow *window() const override { return shown->window(); }
  QAccessibleInterface *parent() const override {
    if (up == shown->root) return shown;
    return up;
  }
  int childCount() const override { return int(children.size()); }
  QAccessibleInterface *child(int at) const override { return children.value(at); }
  int indexOfChild(const QAccessibleInterface *child) const override {
    for (int at = 0; at < childCount(); at++)
      if (children[at] == child) return at;
    return -1;
  }
  QAccessibleInterface *childAt(int x, int y) const override {
    // What comes later is in front.
    for (int at = childCount(); at-- > 0;)
      if (children[at]->rect().contains(x, y)) return children[at];
    return nullptr;
  }
  QAccessibleInterface *focusChild() const override {
    for (Item *at = shown->focused; at; at = at->up)
      if (at == this) return shown->focused;
    return nullptr;
  }
  QString text(QAccessible::Text what) const override {
    return what == QAccessible::Name ? now.label : what == QAccessible::Value ? now.value : what == QAccessible::Description ? now.hint : QString();
  }
  void setText(QAccessible::Text what, const QString &text) override {
    if (what == QAccessible::Value) shown->assist(now.is.id, MOSAIC_SET_TEXT, text);
  }
  QRect rect() const override { return placed(now.is.x, now.is.y, now.is.width, now.is.height); }
  QAccessible::Role role() const override { return role_of(now.role); }
  QAccessible::State state() const override;
  void *interface_cast(QAccessible::InterfaceType type) override {
    if (type == QAccessible::ActionInterface) return static_cast<QAccessibleActionInterface *>(this);
    if (type == QAccessible::ValueInterface && now.is.has_range) return static_cast<QAccessibleValueInterface *>(this);
    if (type == QAccessible::TextInterface && is_field()) return static_cast<QAccessibleTextInterface *>(this);
    if (type == QAccessible::EditableTextInterface && is_field()) return static_cast<QAccessibleEditableTextInterface *>(this);
    return nullptr;
  }

  // What can be done.
  QStringList actionNames() const override {
    QStringList names;
    if (now.is.actions & MOSAIC_PRESS) names << (now.is.checked < 0 ? pressAction() : toggleAction());
    if (now.is.actions & MOSAIC_FOCUS) names << setFocusAction();
    if (now.is.actions & MOSAIC_INCREMENT) names << increaseAction();
    if (now.is.actions & MOSAIC_DECREMENT) names << decreaseAction();
    return names;
  }
  void doAction(const QString &name) override {
    if (name == pressAction() || name == toggleAction()) shown->assist(now.is.id, MOSAIC_PRESS);
    if (name == setFocusAction()) shown->assist(now.is.id, MOSAIC_FOCUS);
    if (name == increaseAction()) shown->assist(now.is.id, MOSAIC_INCREMENT);
    if (name == decreaseAction()) shown->assist(now.is.id, MOSAIC_DECREMENT);
  }
  QStringList keyBindingsForAction(const QString &) const override { return {}; }

  // The value of a slider. It only goes in steps.
  QVariant currentValue() const override { return double(now.is.now); }
  QVariant minimumValue() const override { return double(now.is.min); }
  QVariant maximumValue() const override { return double(now.is.max); }
  QVariant minimumStepSize() const override { return 0.0; }
  void setCurrentValue(const QVariant &value) override {
    if (value.toDouble() != double(now.is.now)) shown->assist(now.is.id, value.toDouble() > double(now.is.now) ? MOSAIC_INCREMENT : MOSAIC_DECREMENT);
  }

  // The text of a field. Mosaic doesn't say where each letter is, only where the caret is.
  int from() const { return MosaicView::units(now.value, now.is.from); }
  int cursorPosition() const override { return MosaicView::units(now.value, now.is.to); }
  int characterCount() const override { return int(now.value.size()); }
  QString text(int from, int to) const override { return now.value.mid(from, to - from); }
  int selectionCount() const override { return now.is.from != now.is.to; }
  void selection(int, int *start, int *end) const override {
    *start = std::min(from(), cursorPosition());
    *end = std::max(from(), cursorPosition());
  }
  void setSelection(int, int start, int end) override {
    shown->select(now.is.id, MosaicView::characters(now.value, start), MosaicView::characters(now.value, end));
  }
  void addSelection(int start, int end) override { setSelection(0, start, end); }
  void removeSelection(int) override { setCursorPosition(cursorPosition()); }
  void setCursorPosition(int at) override { setSelection(0, at, at); }
  QRect characterRect(int at) const override {
    mosaic_field field{};
    const bool is_caret = shown->focused == this && at == cursorPosition() && mosaic_text_field(shown->view->instance(), &field);
    return is_caret ? placed(field.x, field.y, field.width, field.height) : QRect();
  }
  int offsetAtPoint(const QPoint &) const override { return -1; }
  void scrollToSubstring(int, int) override { shown->assist(now.is.id, MOSAIC_SHOW); }
  QString attributes(int, int *start, int *end) const override {
    *start = 0, *end = characterCount();
    return {};
  }
  void replaceText(int from, int to, const QString &text) override {
    shown->assist(now.is.id, MOSAIC_SET_TEXT, now.value.left(from) + text + now.value.mid(to));
  }
  void insertText(int at, const QString &text) override { replaceText(at, at, text); }
  void deleteText(int from, int to) override { replaceText(from, to, {}); }

  Shown *shown;
  Item *up = nullptr;
  QList<Item *> children;
  Said now, was;
};

QAccessible::State Item::state() const {
  const mosaic_item &is = now.is;
  QAccessible::State state;
  state.disabled = is.disabled;
  state.invisible = !shown->view->isVisible();
  state.offscreen = is.width <= 0 || is.height <= 0;
  state.focusable = (is.actions & MOSAIC_FOCUS) != 0;
  state.focused = shown->focused == this;
  state.checkable = is.checked >= 0;
  state.checked = is.checked == 1;
  state.checkStateMixed = is.checked == 2;
  state.expandable = is.expanded >= 0;
  state.expanded = is.expanded == 1;
  state.collapsed = is.expanded == 0;
  state.selected = is.selected;
  state.selectable = is.selected || now.role == "option" || now.role == "tab" || now.role == "tree_item";
  state.multiSelectable = is.several;
  state.modal = is.modal;
  state.selectableText = is_field();
  state.editable = is_field() && !is.read_only;
  state.readOnly = is.read_only;
  state.multiLine = is.multiline;
  state.passwordEdit = is.secure;
  state.searchEdit = now.role == "search_field";
  return state;
}

/// Tells what is different from the last time.
void Item::tell(bool is_new) {
  const bool is_renamed = now.label != was.label, is_rewritten = now.value != was.value;
  if (is_new) {
    send(QAccessibleEvent(this, QAccessible::ObjectCreated));
  } else {
    if (is_renamed) send(QAccessibleEvent(this, QAccessible::NameChanged));
    if (now.hint != was.hint) send(QAccessibleEvent(this, QAccessible::DescriptionChanged));
    if (is_rewritten && is_field()) {
      // Only what was written, and not what is the same before and behind it.
      const qsizetype shorter = std::min(now.value.size(), was.value.size());
      qsizetype before = 0, behind = 0;
      while (before < shorter && now.value[before] == was.value[before]) before++;
      while (behind < shorter - before && now.value[now.value.size() - 1 - behind] == was.value[was.value.size() - 1 - behind]) behind++;
      const auto middle = [&](const QString &text) { return text.mid(before, text.size() - before - behind); };
      send(QAccessibleTextUpdateEvent(this, int(before), middle(was.value), middle(now.value)));
    } else if (is_rewritten) {
      send(QAccessibleValueChangeEvent(this, now.is.has_range ? currentValue() : QVariant(now.value)));
    }
    if (now.is.to >= 0 && (now.is.from != was.is.from || now.is.to != was.is.to)) {
      if (selectionCount()) send(QAccessibleTextSelectionEvent(this, from(), cursorPosition()));
      else send(QAccessibleTextCursorEvent(this, cursorPosition()));
    }
    QAccessible::State other;
    other.disabled = now.is.disabled != was.is.disabled;
    other.checked = now.is.checked != was.is.checked;
    other.expanded = now.is.expanded != was.is.expanded;
    other.selected = now.is.selected != was.is.selected;
    if (other.disabled || other.checked || other.expanded || other.selected) send(QAccessibleStateChangeEvent(this, other));
  }
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
  if (now.is.live && (is_renamed || is_rewritten) && !is_field()) {
    QAccessibleAnnouncementEvent aloud(shown->view, (now.label + ' ' + now.value).trimmed());
    if (now.is.live == 2) aloud.setPoliteness(QAccessible::AnnouncementPoliteness::Assertive);
    QAccessible::updateAccessibility(&aloud);
  }
#endif
}

int Shown::childCount() const { return asked() ? root->childCount() : 0; }
QAccessibleInterface *Shown::child(int at) const { return asked() ? root->child(at) : nullptr; }
int Shown::indexOfChild(const QAccessibleInterface *child) const { return asked() ? root->indexOfChild(child) : -1; }
QAccessibleInterface *Shown::childAt(int x, int y) const { return asked() ? root->childAt(x, y) : nullptr; }
QAccessible::Role Shown::role() const { return asked() ? root->role() : QAccessible::Grouping; }
QAccessibleInterface *Shown::focusChild() const {
  if (!view->hasFocus()) return nullptr;
  if (asked() && focused) return focused;
  return const_cast<Shown *>(this);
}
QString Shown::text(QAccessible::Text what) const {
  const QString own = QAccessibleWidget::text(what);
  return own.isEmpty() && asked() ? root->text(what) : own;
}

void Shown::assist(uint64_t item, int action, const QString &text) {
  if (action == MOSAIC_FOCUS) view->setFocus(Qt::OtherFocusReason);
  mosaic_assist(view->instance(), item, action, text.toUtf8().constData());
  view->soon();
}

void Shown::select(uint64_t item, int from, int to) {
  assist(item, MOSAIC_FOCUS);
  mosaic_select(view->instance(), uint32_t(from), uint32_t(to));
}

void Shown::read(bool tells) {
  mosaic_tree tree{};
  const bool is_other = view->instance() && mosaic_access(view->instance(), &tree);
  QSet<Item *> added;
  if (is_other || !is_read || !view->instance()) {
    QSet<uint64_t> there;
    for (size_t i = 0; i < tree.count; i++) there << tree.items[i].id;
    QList<uint64_t> gone;
    for (auto at = items.cbegin(); at != items.cend(); ++at)
      if (!there.contains(at.key())) gone << at.key();
    if (is_other)
      for (const uint64_t id : std::as_const(gone)) send(QAccessibleEvent(items.value(id), QAccessible::ObjectDestroyed));

    for (size_t i = 0; i < tree.count; i++) {
      const mosaic_item &from = tree.items[i];
      Item *item = items.value(from.id);
      if (!item) {
        item = new Item(this);
        items[from.id] = item;
        ids[from.id] = QAccessible::registerAccessibleInterface(item);
        added << item;
      }
      // Whatever is around it came before it.
      item->take(from, items.value(from.parent));
    }
    for (const uint64_t id : std::as_const(gone)) {
      if (told_focus == items.take(id)) told_focus = nullptr;
      QAccessible::deleteAccessibleInterface(ids.take(id));
    }
    root = tree.count ? items.value(tree.items[0].id) : nullptr;
    focus = tree.focus;
    // In a list that belongs to a field, it is the entry that Enter would choose.
    if (const Item *at = items.value(focus); at && at->now.is.active) focus = at->now.is.active;
  }
  focused = view->hasFocus() ? items.value(focus) : nullptr;
  if (focused == root) focused = nullptr;

  if (is_other && is_read && tells) {
    for (size_t i = 1; i < tree.count; i++) { // the first one is the widget
      Item *item = items.value(tree.items[i].id);
      item->tell(added.contains(item));
    }
#if QT_VERSION >= QT_VERSION_CHECK(6, 8, 0)
    if (tree.said) send(QAccessibleAnnouncementEvent(view, QString::fromUtf8(tree.said)));
#endif
  }
  is_read = true;
  if (!tells) return view->soon(); // Whoever asks can't hear of the focus at the same time.
  if (focused && focused != told_focus) send(QAccessibleEvent(focused, QAccessible::Focus));
  told_focus = focused;
}

QAccessibleInterface *make(const QString &, QObject *object) {
  auto *view = qobject_cast<MosaicView *>(object);
  return view && view->instance() ? new Shown(view) : nullptr;
}

void install() { QAccessible::installFactory(make); }

} // namespace

Q_COREAPP_STARTUP_FUNCTION(install)
```

## Build and ship

`CMakeLists.txt` takes the library as it is:

```cmake qt/CMakeLists.txt
cmake_minimum_required(VERSION 3.21)
project(shop LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 17)
set(CMAKE_AUTOMOC ON)
find_package(Qt6 REQUIRED COMPONENTS Widgets)

set(BOOKS ${CMAKE_SOURCE_DIR}/mosaic/dist/lib)
add_library(books SHARED IMPORTED)
target_include_directories(books INTERFACE ${BOOKS})
if(WIN32)
  set_target_properties(books PROPERTIES IMPORTED_LOCATION ${BOOKS}/books.dll IMPORTED_IMPLIB ${BOOKS}/books.lib)
elseif(APPLE)
  set_target_properties(books PROPERTIES IMPORTED_LOCATION ${BOOKS}/libbooks.dylib)
else()
  set_target_properties(books PROPERTIES IMPORTED_LOCATION ${BOOKS}/libbooks.so)
endif()

add_executable(shop main.cpp mosaic_view.cpp mosaic_view.h mosaic_access.cpp review_widget.h)
target_link_libraries(shop PRIVATE Qt6::Widgets books)
```

- Run `mosaic build mosaic --lib` before CMake, on each system that you build for: the library is always for the system that made it.
- Give the shared library away with your program: beside it on Windows, in `Contents/Frameworks` on a Mac, and on Linux in a folder that the `INSTALL_RPATH` of your program names, such as `$ORIGIN/../lib`. If there is a folder `assets` in `dist/lib`, it goes beside your program.
- `licenses.txt` has to come along too.
- A program can have only one *static* library made by Mosaic. Put all components into one package, or use shared ones.
- If the code in Mosaic stops because of a mistake, such as an index that is out of range, your whole program ends, with the code 70 and a message. `mosaic_on_stop` lets you save something before that.

## What is missing

- **Screen readers** aren't told where each letter of a text field is, which row and column a cell is in, which level a heading has, and how many entries a long list has in all. What a component wants to have read out at once, such as "Saved", needs Qt 6.8.
- **The height for another width** isn't known before the widget has that width. So a layout can need a moment until everything fits.
- **After a click somewhere else** in your program, Tab goes on in the component behind the view that had the focus there last, and not at the first one.
- **Shortcuts of your program** come first, also while somebody types in the component. One for a single letter, or for Ctrl+Z, takes that key away from it.
- `mosaic_open_window` and `mosaic_run` have a loop of their own. They are for programs without Qt, so don't call them here.

---

[Contents](README.md) · [Into React](into-react.md) · [Into SwiftUI](into-swiftui.md) · [Into Android](into-android.md) · [Other languages](18-other-languages.md)
