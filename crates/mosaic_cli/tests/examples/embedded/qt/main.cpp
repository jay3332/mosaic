// Uses the widget of `docs/guide/into-qt.md` as somebody with a mouse and somebody with a keyboard does.
#include <QtWidgets>
#include <cstdio>

#include "review_widget.h"

static int wrong;
#define CHECK(what) ((what) ? (void)0 : (void)(wrong++, printf("line %d: this isn't so: %s\n", __LINE__, #what)))

static void wait(int ms) {
  QEventLoop loop;
  QTimer::singleShot(ms, &loop, &QEventLoop::quit);
  loop.exec();
}

/// How many pixels have the color of a star that is given.
static int filled(QWidget &widget) {
  const QImage picture = widget.grab().toImage();
  int count = 0;
  for (int y = 0; y < picture.height(); y++)
    for (int x = 0; x < picture.width(); x++) {
      const QColor color = picture.pixelColor(x, y);
      count += color.red() > 180 && color.green() > 90 && color.green() < 190 && color.blue() < 60;
    }
  return count;
}

static void click(QWidget &widget, QPointF at) {
  const QPointF there = widget.mapToGlobal(at);
  QMouseEvent move(QEvent::MouseMove, at, there, Qt::NoButton, Qt::NoButton, Qt::NoModifier);
  QMouseEvent down(QEvent::MouseButtonPress, at, there, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
  QMouseEvent up(QEvent::MouseButtonRelease, at, there, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
  for (QMouseEvent *event : {&move, &down, &up}) QApplication::sendEvent(&widget, event);
}

static void press(int key) {
  QWidget *widget = QApplication::focusWidget();
  if (!widget) return void(wrong++, puts("nothing has the focus"));
  QKeyEvent down(QEvent::KeyPress, key, Qt::NoModifier), up(QEvent::KeyRelease, key, Qt::NoModifier);
  QApplication::sendEvent(widget, &down);
  QApplication::sendEvent(widget, &up);
}

int main(int count, char **arguments) {
  QApplication app(count, arguments);
  app.setPalette(QPalette(Qt::white));
  QWidget window;
  auto *layout = new QVBoxLayout(&window);
  auto *before = new QLineEdit, *after = new QLineEdit;
  auto *review = new ReviewWidget;
  int told = 0;
  QObject::connect(review, &ReviewWidget::rated, [&](int stars) { told = stars, review->setStars(stars); });
  review->setTitle(QString::fromUtf8("Emma, Großstadt"));
  review->setStars(2);
  review->setFixedSize(300, 84);
  for (QWidget *widget : std::initializer_list<QWidget *>{before, review, after}) layout->addWidget(widget);
  window.show();
  window.activateWindow();
  wait(400);
  const int two = filled(*review);
  CHECK(two > 100);

  click(*review, {16 + 3 * 24 + 12, 16 + 20 + 8 + 12});
  wait(400);
  CHECK(told == 4);
  CHECK(filled(*review) > two * 17 / 10);
  if (count > 1) review->grab().save(QString::fromUtf8(arguments[1]));

  before->setFocus();
  press(Qt::Key_Tab);
  CHECK(QApplication::focusWidget() == review);
  press(Qt::Key_Right);
  wait(100);
  CHECK(told == 5);
  press(Qt::Key_Tab);
  CHECK(QApplication::focusWidget() == after);
  press(Qt::Key_Backtab);

  // Several at a time, and one that goes while the others stay.
  auto *second = new ReviewWidget(&window);
  second->setTitle("Dune");
  layout->addWidget(second);
  wait(100);
  delete review;
  second->setStars(3);
  wait(400);
  CHECK(filled(*second) > two);
  puts(wrong ? "wrong" : "done: values in, events out, mouse and keys");
  return wrong != 0;
}
