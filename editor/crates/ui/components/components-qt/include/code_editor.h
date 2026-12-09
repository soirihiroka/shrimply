#pragma once

#include <QQuickFramebufferObject>
#include <QStringList>
#include <memory>
#include "rust/cxx.h"

namespace shrimply {

struct CodeEditorState;
class CodeEditorRenderer;
void write_editor_clipboard(rust::Str text);
rust::String read_editor_clipboard();

class CodeEditorItem : public QQuickFramebufferObject {
    Q_OBJECT
    Q_PROPERTY(QString source READ source WRITE setSource NOTIFY sourceChanged)
    Q_PROPERTY(QStringList names READ names WRITE setNames NOTIFY namesChanged)
    Q_PROPERTY(QString copilotKind READ copilotKind WRITE setCopilotKind NOTIFY copilotKindChanged)
    Q_PROPERTY(bool dark READ dark WRITE setDark NOTIFY darkChanged)
    Q_PROPERTY(QString hoverText READ hoverText NOTIFY hoverTextChanged)

public:
    explicit CodeEditorItem(QQuickItem *parent = nullptr);
    ~CodeEditorItem() override;
    QString source() const;
    Q_INVOKABLE void setSource(const QString &value);
    Q_INVOKABLE void commit();
    QString hoverText();
    QStringList names() const;
    void setNames(const QStringList &names);
    QString copilotKind() const { return copilotKind_; }
    void setCopilotKind(const QString &kind);
    bool dark() const;
    void setDark(bool dark);
    Renderer *createRenderer() const override;

signals:
    void sourceChanged();
    void namesChanged();
    void copilotKindChanged();
    void darkChanged();
    void hoverTextChanged();
    void edited(const QString &source);
    void committed();

protected:
    bool event(QEvent *event) override;
    void itemChange(ItemChange change, const ItemChangeData &data) override;
    void geometryChange(const QRectF &geometry, const QRectF &old) override;
    void hoverEnterEvent(QHoverEvent *event) override;
    void hoverMoveEvent(QHoverEvent *event) override;
    void hoverLeaveEvent(QHoverEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;
    void keyReleaseEvent(QKeyEvent *event) override;
    void inputMethodEvent(QInputMethodEvent *event) override;
    QVariant inputMethodQuery(Qt::InputMethodQuery query) const override;
    void focusInEvent(QFocusEvent *event) override;
    void focusOutEvent(QFocusEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseDoubleClickEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void mouseUngrabEvent() override;
    void touchEvent(QTouchEvent *event) override;
    void touchUngrabEvent() override;
    void wheelEvent(QWheelEvent *event) override;

private:
    friend class CodeEditorRenderer;
    void refresh();
    std::unique_ptr<CodeEditorState> state_;
    QStringList names_;
    QString copilotKind_;
    bool dark_ = false;
    bool dirty_ = false;
};

} // namespace shrimply
