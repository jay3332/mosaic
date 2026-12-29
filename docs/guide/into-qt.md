# Into a program with Qt

You have a program with Qt Widgets in C++, and want one part of it in Mosaic. This page puts a component in as a `QWidget`, gives it values, hears its events, and ships it.

> **What exists today.** `mosaic build --lib` makes a library for C from a component, for the system that you are on: Linux, macOS or Windows. There is no finished widget for Qt. The library paints into memory and takes the mouse and the keys from you, and the class below does this for all components. Three things are missing, and may decide for you: [screen readers, Tab inside of a component, and a size of its own](#what-is-missing).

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
public:
  explicit MosaicView(mosaic_view *view, QWidget *parent = nullptr);
  ~MosaicView() override;
  /// Brings the picture up to date, and gives the ms until it wants that again.
  double follow();

protected:
  /// To be called after something was set.
  static void soon();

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
  void point(QMouseEvent *event, int action);
  mosaic_view *view;
  QSizeF size_then;
  qreal scale_then = 0;
};
```

```cpp qt/mosaic_view.cpp
#include "mosaic_view.h"

#include <QtGui>
#include <QtWidgets>
#include <algorithm>
#include <cmath>

#include "books.h"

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
      {Qt::Key_PageDown, "page_down"}, {Qt::Key_Backspace, "backspace"}};
  QByteArray key = named.value(event->key());
  if (key.isEmpty() && event->key() < Qt::Key_Escape) key = QString(QChar(event->key())).toLower().toUtf8();
  if (key.isEmpty()) return key;
  const int keys = held(event->modifiers());
  if (keys & MOSAIC_SHIFT) key.prepend("shift+");
  if (keys & MOSAIC_CONTROL) key.prepend("control+");
  if (keys & MOSAIC_ALT) key.prepend("alt+");
  if (keys & MOSAIC_META) key.prepend("meta+");
  return key;
}

} // namespace

MosaicView::MosaicView(mosaic_view *view, QWidget *parent) : QWidget(parent), view(view) {
  setFocusPolicy(Qt::StrongFocus);
  setMouseTracking(true);
  setAttribute(Qt::WA_InputMethodEnabled);
  Loop::here().views.append(this);
  soon();
}

MosaicView::~MosaicView() { Loop::here().views.removeOne(this); }

void MosaicView::soon() { Loop::here().soon(); }

double MosaicView::follow() {
  if (size_then != size() || scale_then != devicePixelRatioF()) {
    size_then = size(), scale_then = devicePixelRatioF();
    mosaic_resize(view, width(), height(), scale_then);
  }
  if (mosaic_frame(view)) update();
  return mosaic_next_frame(view);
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
void MosaicView::mousePressEvent(QMouseEvent *event) { point(event, MOSAIC_DOWN); }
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

void MosaicView::inputMethodEvent(QInputMethodEvent *event) {
  if (!event->commitString().isEmpty()) mosaic_type(view, event->commitString().toUtf8().constData());
  event->accept();
  soon();
}

void MosaicView::focusInEvent(QFocusEvent *event) {
  mosaic_focus(view, true);
  // Whoever comes with Tab is at the first thing that can be used, or at the last one.
  if (event->reason() == Qt::TabFocusReason) mosaic_key(view, "tab");
  if (event->reason() == Qt::BacktabFocusReason) mosaic_key(view, "shift+tab");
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
    const auto rate = [](void *self, int32_t stars) { emit static_cast<ReviewWidget *>(self)->rated(stars); };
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
review->setMinimumHeight(84);
layout->addWidget(review);
connect(review, &ReviewWidget::rated, this, [=](int stars) { review->setStars(stars); });
```

- **Values go in** through one function for each property. What is set waits, so several in a row are one change. A function gives `false`, and the old value stays, if the value can't be one of the property. The component is there as soon as all properties without a default have a value.
- **Events come out** through a function that the library calls. You can do everything in it, also set properties.
- **The stars belong to your program.** `Review` shows what it is given, so a press shows nothing until `setStars` was called. If you want it otherwise, give the component a `state`.
- **What can cross** are numbers, `bool`, texts, dimensions, colors, structs of these, and lists of numbers. For a list of books, take a `string` with JSON as the property, and read it with `json.decode` in the component. A build with another type says which one it is.
- **Everything is on one thread**, the one of the interface.
- `background: color.surface` makes the widget opaque. Without it, what is behind the widget shows through.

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

add_executable(shop main.cpp mosaic_view.cpp mosaic_view.h review_widget.h)
target_link_libraries(shop PRIVATE Qt6::Widgets books)
```

- Run `mosaic build mosaic --lib` before CMake, on each system that you build for: the library is always for the system that made it.
- Give the shared library away with your program: beside it on Windows, in `Contents/Frameworks` on a Mac, and on Linux in a folder that the `INSTALL_RPATH` of your program names, such as `$ORIGIN/../lib`. If there is a folder `assets` in `dist/lib`, it goes beside your program.
- `licenses.txt` has to come along too.
- A program can have only one *static* library made by Mosaic. Put all components into one package, or use shared ones.
- If the code in Mosaic stops because of a mistake, such as an index that is out of range, your whole program ends, with the code 70 and a message.

## What is missing

- **Screen readers** find nothing in the widget: the library tells nobody what is in its picture. `setAccessibleName` says at least what it is. If a program has to be usable with a screen reader, don't use this for anything that people need.
- **Tab** goes to the first thing in the component and then to the next widget. Inside of the component, the library would go in a circle and never leave, so the class above doesn't ask it. All other keys work: in the stars here, the arrow up gives one more. In a component with several fields, people reach the others only with the mouse.
- **Its size** isn't known to Qt. Say it yourself, as with `setMinimumHeight` above.
- The pointer keeps its form over links and text fields, and what an input method shows while somebody writes Chinese or Japanese appears only once it is finished.
- `mosaic_open_window` and `mosaic_run` have a loop of their own. They are for programs without Qt, so don't call them here.

---

[Contents](README.md) · [Into React](into-react.md) · [Into SwiftUI](into-swiftui.md) · [Into Android](into-android.md) · [Other languages](18-other-languages.md)
