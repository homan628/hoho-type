#include <QApplication>
#include <QInputMethodEvent>
#include <QVBoxLayout>
#include <QLineEdit>
#include <QSaveFile>

class Entry final : public QLineEdit {
    QString preedit;
    int &activations;
public:
    explicit Entry(int &count) : activations(count) {
        connect(this, &QLineEdit::textChanged, this, [this]() { observe(); });
        connect(this, &QLineEdit::returnPressed, this, [this]() {
            ++activations;
            observe();
        });
    }
    void inputMethodEvent(QInputMethodEvent *event) override {
        preedit = event->preeditString();
        QLineEdit::inputMethodEvent(event);
        observe();
    }
    void observe() {
        QSaveFile file("state");
        if (!file.open(QIODevice::WriteOnly)) qFatal("cannot open Qt state");
        const QString label = echoMode() == QLineEdit::Password ? "password " : "";
        file.write((label + QString::number(activations) + "|" + text() + "|" + preedit).toUtf8());
        if (!file.commit()) qFatal("cannot commit Qt state");
    }
};

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    QWidget window;
    int activations = 0;
    QVBoxLayout box(&window);
    Entry field(activations), secret(activations);
    secret.setEchoMode(QLineEdit::Password);
    box.addWidget(&field);
    box.addWidget(&secret);
    window.setWindowTitle("HoHo Qt smoke");
    window.show();
    window.activateWindow();
    field.setFocus();
    return app.exec();
}
