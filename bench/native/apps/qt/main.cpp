#include <QGuiApplication>
#include <QQmlApplicationEngine>

int main(int count, char **arguments)
{
    QGuiApplication app(count, arguments);
    QQmlApplicationEngine engine;
    QObject::connect(&engine, &QQmlApplicationEngine::objectCreationFailed, &app, [] { QCoreApplication::exit(1); }, Qt::QueuedConnection);
    engine.load(QUrl(QStringLiteral(MAIN_QML)));
    return app.exec();
}
