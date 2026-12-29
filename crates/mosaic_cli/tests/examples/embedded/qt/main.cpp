// Uses the widget of `docs/guide/into-qt.md` as people do with a mouse, a keyboard, an input method and a screen reader.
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

/// The other component of the library, from `fields.mos`.
class FieldsWidget : public MosaicView {
public:
  explicit FieldsWidget(QWidget *parent = nullptr) : FieldsWidget(fields_new(), parent) {}
  ~FieldsWidget() override { fields_free(it); }
  QString first, second;

private:
  FieldsWidget(fields *made, QWidget *parent) : MosaicView(fields_view(made), parent), it(made) {
    const auto sent = [](void *self, const char *first, const char *second) {
      auto *here = static_cast<FieldsWidget *>(self);
      here->first = QString::fromUtf8(first), here->second = QString::fromUtf8(second);
    };
    fields_on_sent(it, sent, this);
  }
  fields *it;
};

// A mouse and a keyboard --------------------------------------------------------------------------------------------------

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

static void point(QWidget &widget, QPointF at) {
  QMouseEvent move(QEvent::MouseMove, at, widget.mapToGlobal(at), Qt::NoButton, Qt::NoButton, Qt::NoModifier);
  QApplication::sendEvent(&widget, &move);
}

static void click(QWidget &widget, QPointF at) {
  point(widget, at);
  const QPointF there = widget.mapToGlobal(at);
  QMouseEvent down(QEvent::MouseButtonPress, at, there, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
  QMouseEvent up(QEvent::MouseButtonRelease, at, there, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
  for (QMouseEvent *event : {&down, &up}) QApplication::sendEvent(&widget, event);
}

static void press(int key, const QString &text = {}) {
  QWidget *widget = QApplication::focusWidget();
  CHECK(widget);
  if (!widget) return;
  const auto shift = key == Qt::Key_Backtab ? Qt::ShiftModifier : Qt::NoModifier;
  QKeyEvent down(QEvent::KeyPress, key, shift, text), up(QEvent::KeyRelease, key, shift, text);
  QApplication::sendEvent(widget, &down);
  QApplication::sendEvent(widget, &up);
  wait(60);
}

// A screen reader ---------------------------------------------------------------------------------------------------------

/// What screen readers were told since the last look.
static QStringList told;

static void hear(QAccessibleEvent *event) {
  QAccessibleInterface *from = event->accessibleInterface();
  // Those of widgets can come from one that is just going.
  const QString name = from && !event->object() ? from->text(QAccessible::Name) : QString();
  QString line = QString::fromLatin1(qAccessibleEventString(event->type())) + ' ' + name;
  if (event->type() == QAccessible::TextUpdated) {
    const auto *update = static_cast<QAccessibleTextUpdateEvent *>(event);
    line += QString(" %1 [%2] [%3]").arg(update->changePosition()).arg(update->textRemoved(), update->textInserted());
  }
  told << line;
}

static bool heard(const QString &line) {
  if (told.contains(line)) return true;
  printf("not heard: %s, but %s\n", qPrintable(line), qPrintable(told.join("; ")));
  return false;
}

/// The first item in another one with this role and name.
static QAccessibleInterface *item(QAccessibleInterface *in, QAccessible::Role role, const QString &name) {
  for (int at = 0; in && at < in->childCount(); at++) {
    QAccessibleInterface *child = in->child(at);
    CHECK(child && child->parent() == in && in->indexOfChild(child) == at);
    if (!child) continue;
    if (child->role() == role && child->text(QAccessible::Name) == name) return child;
    if (QAccessibleInterface *found = item(child, role, name)) return found;
  }
  return nullptr;
}

static QAccessibleInterface *item(QWidget &widget, QAccessible::Role role, const QString &name) {
  QAccessibleInterface *found = item(QAccessible::queryAccessibleInterface(&widget), role, name);
  if (!found) wrong++, printf("there is no %s\n", qPrintable(name));
  return found;
}

/// The middle of an item in its widget.
static QPointF middle(QWidget &widget, QAccessibleInterface *item) {
  return item ? QPointF(widget.mapFromGlobal(item->rect().center())) : QPointF();
}

/// Which widget has the focus, and which item in it.
static QString place(const QList<QWidget *> &widgets) {
  QWidget *widget = QApplication::focusWidget();
  QAccessibleInterface *from = widget ? QAccessible::queryAccessibleInterface(widget) : nullptr;
  QAccessibleInterface *in = from ? from->focusChild() : nullptr;
  return QString::number(widgets.indexOf(widget)) + ' ' + (in && in != from ? in->text(QAccessible::Name) : QString());
}

// The tests -----------------------------------------------------------------------------------------------------------------

static void stars(const char *picture) {
  QWidget window;
  auto *layout = new QVBoxLayout(&window);
  auto *before = new QLineEdit, *after = new QLineEdit;
  auto *review = new ReviewWidget;
  int rated = 0, shown = 0;
  QObject::connect(review, &ReviewWidget::rated, [&](int stars) {
    rated = stars, review->setStars(stars);
    // Such as in a dialog that waits for an answer.
    wait(100);
    shown = filled(*review);
  });
  CHECK(!review->sizeHint().isValid()); // there is nothing before all properties have a value
  review->setTitle(QString::fromUtf8("Emma, Großstadt"));
  review->setStars(2);
  const QSize size = review->sizeHint();
  printf("the stars would like %d by %d\n", size.width(), size.height());
  CHECK(size.width() >= 152 && size.width() < 250 && size.height() > 70 && size.height() < 100);
  for (QWidget *widget : std::initializer_list<QWidget *>{before, review, after}) layout->addWidget(widget);
  window.show();
  window.activateWindow();
  wait(400);
  CHECK(review->height() >= size.height() && review->width() >= size.width());
  const int two = filled(*review);
  CHECK(two > 100);

  const QPointF fourth(16 + 3 * 24 + 12, 16 + 20 + 8 + 12);
  point(*review, fourth);
  wait(60);
  CHECK(review->cursor().shape() == Qt::PointingHandCursor);
  point(*review, {4, 4});
  wait(60);
  CHECK(review->cursor().shape() == Qt::ArrowCursor);
  click(*review, fourth);
  wait(400);
  CHECK(rated == 4 && shown > two * 17 / 10);
  if (picture) review->grab().save(QString::fromUtf8(picture));

  // The star still has the focus in the component. Whoever comes back with Tab gets there and not past it.
  before->setFocus();
  press(Qt::Key_Tab);
  CHECK(QApplication::focusWidget() == review);
  press(Qt::Key_Up);
  wait(200);
  CHECK(rated == 5);
  press(Qt::Key_Tab);
  CHECK(QApplication::focusWidget() == after);
  press(Qt::Key_Backtab);
  CHECK(QApplication::focusWidget() == review);
  press(Qt::Key_Backtab);
  CHECK(QApplication::focusWidget() == before);

  // A screen reader finds the stars, and gives three.
  QAccessibleInterface *all = QAccessible::queryAccessibleInterface(review);
  CHECK(all && all->childCount() > 0 && item(*review, QAccessible::StaticText, QString::fromUtf8("Emma, Großstadt")));
  CHECK(item(*review, QAccessible::Grouping, "Your rating: 5 of 5"));
  QAccessibleInterface *third = item(*review, QAccessible::RadioButton, "3");
  CHECK(third && third->state().checkable && !third->state().checked && item(*review, QAccessible::RadioButton, "5")->state().checked);
  CHECK(third && third->actionInterface() && third->actionInterface()->actionNames().contains(QAccessibleActionInterface::toggleAction()));
  CHECK(review->rect().contains(middle(*review, third).toPoint()));
  wait(60);
  told.clear();
  if (third) third->actionInterface()->doAction(QAccessibleActionInterface::toggleAction());
  wait(300);
  CHECK(rated == 3 && third && third->state().checked);
  CHECK(heard("NameChanged Your rating: 3 of 5") && heard("StateChanged 3") && heard("StateChanged 5"));

  // A longer title wants more room.
  review->setTitle("A title that is a good deal longer than the stars below it are wide");
  wait(100);
  CHECK(review->sizeHint().width() > size.width() + 50);

  // Several at a time, and one that goes while the others stay.
  const QAccessible::Id id = QAccessible::uniqueId(all), of_third = QAccessible::uniqueId(third);
  CHECK(QAccessible::accessibleInterface(id) && QAccessible::accessibleInterface(of_third));
  auto *second = new ReviewWidget(&window);
  second->setTitle("Dune");
  layout->addWidget(second);
  wait(100);
  delete review;
  CHECK(!QAccessible::accessibleInterface(id) && !QAccessible::accessibleInterface(of_third));
  second->setStars(3);
  wait(400);
  CHECK(filled(*second) > two);
}

static void tab() {
  QWidget window;
  auto *layout = new QHBoxLayout(&window);
  auto *before = new QLineEdit, *after = new QLineEdit;
  auto *left = new FieldsWidget, *right = new FieldsWidget;
  const QList<QWidget *> widgets{before, left, right, after};
  for (QWidget *widget : widgets) layout->addWidget(widget);
  window.show();
  window.activateWindow();
  before->setFocus();
  wait(300);
  const QStringList way{"0 ", "1 First", "1 Second", "1 Send", "2 First", "2 Second", "2 Send", "3 "};
  QStringList there{place(widgets)}, back;
  for (int i = 0; i < 7; i++) press(Qt::Key_Tab), there << place(widgets);
  for (int i = 0; i < 8; i++) back.prepend(place(widgets)), press(Qt::Key_Backtab);
  printf("there: %s\nback: %s\n", qPrintable(there.join(", ")), qPrintable(back.join(", ")));
  CHECK(there == way && back == way);

  // Only to find out what happens there.
  for (FieldsWidget *it : {right, left})
    for (const char *name : {"Second", "First", "Second"}) {
      after->setFocus();
      wait(60);
      const QPointF at = middle(*it, item(*it, QAccessible::EditableText, name));
      QStringList line{place(widgets)};
      point(*it, at);
      line << QString::number(int(it->cursor().shape()));
      const QPointF there = it->mapToGlobal(at);
      QMouseEvent down(QEvent::MouseButtonPress, at, there, Qt::LeftButton, Qt::LeftButton, Qt::NoModifier);
      QApplication::sendEvent(it, &down);
      line << place(widgets) << (down.isAccepted() ? "taken" : "left");
      wait(60);
      line << place(widgets) << QString::number(int(it->cursor().shape()));
      QMouseEvent up(QEvent::MouseButtonRelease, at, there, Qt::LeftButton, Qt::NoButton, Qt::NoModifier);
      QApplication::sendEvent(it, &up);
      line << place(widgets);
      wait(60);
      line << place(widgets);
      wait(500);
      line << place(widgets) << QString::number(it->inputMethodQuery(Qt::ImEnabled).toBool());
      printf("%s at %g %g in %d %d of %d %d, window %d %d: %s\n", name, at.x(), at.y(), it->x(), it->y(), it->width(), it->height(), window.width(),
             window.height(), qPrintable(line.join(", ")));
      mosaic_tree tree;
      mosaic_access(it->instance(), &tree);
      for (size_t i = 0; i < tree.count; i++) {
        const mosaic_item &one = tree.items[i];
        printf("  %s %s %g %g %g %g%s\n", one.role, one.label, one.x, one.y, one.width, one.height, one.id == tree.focus ? " focus" : "");
      }
    }
  after->setFocus();
  wait(60);

  // A click goes to a field, and Tab goes on from there.
  click(*right, middle(*right, item(*right, QAccessible::EditableText, "Second")));
  wait(60);
  printf("after the click: %s\n", qPrintable(place(widgets)));
  CHECK(place(widgets) == "2 Second");
  press(Qt::Key_Tab);
  CHECK(place(widgets) == "2 Send");
  press(Qt::Key_Tab);
  CHECK(place(widgets) == "3 ");
  click(*left, middle(*left, item(*left, QAccessible::EditableText, "First")));
  wait(60);
  CHECK(place(widgets) == "1 First");
  press(Qt::Key_Backtab);
  CHECK(place(widgets) == "0 ");

  // Nothing else in the window can have the focus, so Tab goes round.
  left->setFocus();
  for (QWidget *widget : std::initializer_list<QWidget *>{before, right, after}) widget->setEnabled(false);
  QStringList round;
  for (int i = 0; i < 4; i++) press(Qt::Key_Tab), round << place(widgets);
  printf("round: %s\n", qPrintable(round.join(", ")));
  CHECK(round == QStringList({"1 First", "1 Second", "1 Send", "1 First"}));
}

static QString text_of(FieldsWidget &widget) { return widget.inputMethodQuery(Qt::ImSurroundingText).toString(); }
static int caret_of(FieldsWidget &widget) { return widget.inputMethodQuery(Qt::ImCursorPosition).toInt(); }

static void compose(QWidget &widget, const QString &open, const QString &done = {}, int from = 0, int length = 0) {
  QInputMethodEvent event(open, {{QInputMethodEvent::Cursor, int(open.size()), 1}});
  event.setCommitString(done, from, length);
  QApplication::sendEvent(&widget, &event);
}

static void writing() {
  QWidget window;
  auto *layout = new QVBoxLayout(&window);
  auto *it = new FieldsWidget;
  layout->addWidget(it);
  window.show();
  window.activateWindow();
  it->setFocus();
  wait(300);
  CHECK(!it->inputMethodQuery(Qt::ImEnabled).toBool());
  QAccessibleInterface *first = item(*it, QAccessible::EditableText, "First");
  click(*it, middle(*it, first));
  wait(60);
  CHECK(it->cursor().shape() == Qt::IBeamCursor);
  CHECK(it->inputMethodQuery(Qt::ImEnabled).toBool());

  // An accent and its letter: first the accent alone, which isn't in the text yet.
  const int before = int(it->inputMethodQuery(Qt::ImCursorRectangle).toRectF().x());
  const QImage empty = it->grab().toImage();
  compose(*it, QString::fromUtf8("´"));
  wait(60);
  CHECK(text_of(*it).isEmpty() && it->grab().toImage() != empty);
  CHECK(it->inputMethodQuery(Qt::ImCursorRectangle).toRectF().x() > before);
  told.clear();
  compose(*it, {}, QString::fromUtf8("é"));
  CHECK(text_of(*it) == QString::fromUtf8("é") && caret_of(*it) == 1);
  press(Qt::Key_X, "x");
  CHECK(text_of(*it) == QString::fromUtf8("éx"));
  CHECK(heard("TextUpdated First 1 [] [x]") && heard("TextCaretMoved First"));
  // One that is given up leaves nothing.
  compose(*it, "k");
  compose(*it, {});
  CHECK(text_of(*it) == QString::fromUtf8("éx") && caret_of(*it) == 2);
  // A correction, and a character that has two units in Qt.
  compose(*it, {}, "e", -2, 1);
  CHECK(text_of(*it) == "ex" && caret_of(*it) == 1);
  compose(*it, {}, QString::fromUtf8("😀"));
  CHECK(text_of(*it) == QString::fromUtf8("e😀x") && caret_of(*it) == 3);
  QInputMethodEvent select({}, {{QInputMethodEvent::Selection, 1, 2}});
  QApplication::sendEvent(it, &select);
  CHECK(it->inputMethodQuery(Qt::ImCurrentSelection).toString() == QString::fromUtf8("😀"));
  press(Qt::Key_Exclam, "!");
  CHECK(text_of(*it) == "e!x" && caret_of(*it) == 2);
  const QRectF caret = it->inputMethodQuery(Qt::ImCursorRectangle).toRectF();
  CHECK(first && caret.height() > 5 && first->rect().contains(it->mapToGlobal(caret.center().toPoint())));
  press(Qt::Key_Tab);
  CHECK(it->inputMethodQuery(Qt::ImHints).toInt() & Qt::ImhEmailCharactersOnly);

  // A screen reader reads the field and writes in it.
  QAccessibleTextInterface *text = first ? first->textInterface() : nullptr;
  CHECK(text && text->text(0, text->characterCount()) == "e!x" && first->state().editable && !first->state().focused);
  if (first && first->editableTextInterface()) first->editableTextInterface()->replaceText(1, 2, "mor");
  wait(100);
  CHECK(first && first->text(QAccessible::Value) == "emorx" && heard("TextUpdated First 1 [!] [mor]"));
  if (text) text->setSelection(0, 1, 4);
  wait(100);
  int start = 0, end = 0;
  if (text) text->selection(0, &start, &end);
  CHECK(start == 1 && end == 4 && first->state().focused && text->selectionCount() == 1);
  QAccessibleInterface *loud = item(*it, QAccessible::Slider, "Loud");
  CHECK(loud && loud->valueInterface() && loud->valueInterface()->currentValue().toDouble() == 3);
  if (loud) loud->actionInterface()->doAction(QAccessibleActionInterface::increaseAction());
  wait(100);
  CHECK(loud && loud->valueInterface()->currentValue().toDouble() == 4 && heard("ValueChanged Loud"));
  QAccessibleInterface *all = QAccessible::queryAccessibleInterface(it), *send = item(*it, QAccessible::Button, "Send");
  CHECK(send && all->childAt(send->rect().center().x(), send->rect().center().y()) == send);
  told.clear();
  if (send) send->actionInterface()->doAction(QAccessibleActionInterface::setFocusAction());
  wait(100);
  CHECK(place({it}) == "0 Send" && heard("Focus Send"));
  if (send) send->actionInterface()->doAction(QAccessibleActionInterface::pressAction());
  wait(100);
  CHECK(it->first == "emorx" && it->second.isEmpty());

  // What comes and goes, and the size with it.
  const int height = it->sizeHint().height();
  told.clear();
  first->setText(QAccessible::Value, "more");
  wait(100);
  CHECK(item(*it, QAccessible::StaticText, "One more line") && heard("ObjectCreated One more line") && it->sizeHint().height() > height + 10);
  first->setText(QAccessible::Value, "less");
  wait(100);
  CHECK(heard("ObjectDestroyed One more line") && it->sizeHint().height() == height);
}

int main(int count, char **arguments) {
  setvbuf(stdout, nullptr, _IONBF, 0);
  QApplication app(count, arguments);
  app.setPalette(QPalette(Qt::white));
  QAccessible::installUpdateHandler(hear);
  stars(count > 1 ? arguments[1] : nullptr);
  tab();
  writing();
  puts(wrong ? "wrong" : "done: values in, events out, mouse, keys, input method, sizes and screen reader");
  return wrong != 0;
}
