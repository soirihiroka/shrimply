#include "code_editor.h"
#include "shrimply-components-qt/src/code_editor.cxx.h"

#include <QClipboard>
#include <QCursor>
#include <QGuiApplication>
#include <QHoverEvent>
#include <QInputMethod>
#include <QInputMethodEvent>
#include <QKeyEvent>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMouseEvent>
#include <QOpenGLContext>
#include <QOpenGLFramebufferObject>
#include <QOpenGLFunctions>
#include <QPointer>
#include <QQuickOpenGLUtils>
#include <QQuickWindow>
#include <QTouchEvent>
#include <QTimer>
#include <QWheelEvent>
#include <cmath>
#include <optional>
#include <utility>

namespace shrimply {

struct CodeEditorState {
    rust::Box<QtCodeEditor> editor = new_code_editor();
    std::shared_ptr<rust::Box<QtCodeCanvas>> canvas;
    QSize size;
    std::optional<int> touch;
    std::optional<QPointF> hover;
    QTimer copilot;
    QTimer motion;
};

class CodeEditorRenderer final : public QQuickFramebufferObject::Renderer {
public:
    ~CodeEditorRenderer() override {
        if (context_ && context_.data() == QOpenGLContext::currentContext()) presenter_->destroy();
    }

    void synchronize(QQuickFramebufferObject *item) override {
        const auto &state = *static_cast<CodeEditorItem *>(item)->state_;
        canvas_ = state.canvas;
        if (size_ != state.size && state.size.isValid()) {
            size_ = state.size;
            invalidateFramebufferObject();
        }
    }

    QOpenGLFramebufferObject *createFramebufferObject(const QSize &size) override {
        return new QOpenGLFramebufferObject(size_.isValid() ? size_ : size);
    }

    void render() override {
        if (!context_) context_ = QOpenGLContext::currentContext();
        if (!canvas_ || !presenter_->present(**canvas_)) {
            auto *gl = QOpenGLContext::currentContext()->functions();
            gl->glDisable(GL_SCISSOR_TEST);
            gl->glColorMask(GL_TRUE, GL_TRUE, GL_TRUE, GL_TRUE);
            gl->glClearColor(0, 0, 0, 0);
            gl->glClear(GL_COLOR_BUFFER_BIT);
        }
        QQuickOpenGLUtils::resetOpenGLState();
    }

private:
    rust::Box<QtCodePresenter> presenter_ = new_code_presenter();
    QPointer<QOpenGLContext> context_;
    std::shared_ptr<rust::Box<QtCodeCanvas>> canvas_;
    QSize size_;
};

static rust::Str utf8(const QByteArray &text) {
    return {text.constData(), static_cast<size_t>(text.size())};
}

static QString qstring(rust::Str text) {
    return QString::fromUtf8(text.data(), static_cast<qsizetype>(text.size()));
}

static bool formatShortcut(QKeyEvent *event) {
#ifdef Q_OS_MACOS
    if (event->key() == Qt::Key_S && event->modifiers() == Qt::MetaModifier) return true;
#endif
    return event->matches(QKeySequence::Save);
}

static bool definitionControl(Qt::KeyboardModifiers modifiers) {
#ifdef Q_OS_MACOS
    if (modifiers.testFlag(Qt::MetaModifier)) return true;
#endif
    return modifiers.testFlag(Qt::ControlModifier);
}

static QJsonObject modifierJson(Qt::KeyboardModifiers modifiers) {
    bool meta = modifiers.testFlag(Qt::MetaModifier);
#ifdef Q_OS_MACOS
    meta = modifiers.testFlag(Qt::ControlModifier);
#endif
    return {
        {"control", definitionControl(modifiers)}, {"meta", meta},
        {"shift", modifiers.testFlag(Qt::ShiftModifier)}, {"alt", modifiers.testFlag(Qt::AltModifier)},
    };
}

static QByteArray keyJson(QKeyEvent *event) {
    auto input = modifierJson(event->modifiers());
    input.insert("key", QKeySequence(event->key()).toString(QKeySequence::PortableText));
    return QJsonDocument(input).toJson(QJsonDocument::Compact);
}

static QByteArray pointerJson(QPointF point, double time,
    Qt::KeyboardModifiers modifiers = {}, int id = 0, bool touch = false) {
    auto input = modifierJson(modifiers);
    input.insert("id", id);
    input.insert("x", point.x());
    input.insert("y", point.y());
    input.insert("time", time);
    input.insert("touch", touch);
    return QJsonDocument(input).toJson(QJsonDocument::Compact);
}

void write_editor_clipboard(rust::Str text) {
    QGuiApplication::clipboard()->setText(qstring(text));
}

rust::String read_editor_clipboard() {
    const auto bytes = QGuiApplication::clipboard()->text().toUtf8();
    return rust::String(bytes.constData(), bytes.size());
}

CodeEditorItem::CodeEditorItem(QQuickItem *parent)
    : QQuickFramebufferObject(parent), state_(std::make_unique<CodeEditorState>()) {
    setMirrorVertically(true);
    setTextureFollowsItemSize(false);
    setAcceptedMouseButtons(Qt::LeftButton);
    setAcceptTouchEvents(true);
    setAcceptHoverEvents(true);
    setCursor(QCursor(Qt::IBeamCursor));
    setFlag(ItemAcceptsInputMethod, true);
    setActiveFocusOnTab(true);
    connect(this, &QQuickItem::windowChanged, this, [this] { refresh(); });
    state_->copilot.setInterval(60);
    connect(&state_->copilot, &QTimer::timeout, this, [this] {
        if (state_->editor->tick_copilot()) refresh();
    });
    state_->motion.setInterval(16);
    connect(&state_->motion, &QTimer::timeout, this, [this] {
        const auto frame = state_->editor->tick();
        if (!frame.pending) state_->motion.stop();
        if (frame.redraw) refresh();
    });
}

CodeEditorItem::~CodeEditorItem() = default;
QString CodeEditorItem::source() const { return qstring(state_->editor->source()); }
QStringList CodeEditorItem::names() const { return names_; }
bool CodeEditorItem::dark() const { return dark_; }

void CodeEditorItem::setCopilotKind(const QString &kind) {
    if (copilotKind_ == kind) return;
    copilotKind_ = kind;
    state_->editor->set_copilot_kind(utf8(kind.toUtf8()));
    if (hasActiveFocus() && !kind.isEmpty()) state_->copilot.start();
    else state_->copilot.stop();
    emit copilotKindChanged();
}

QString CodeEditorItem::hoverText() {
    if (!state_->hover) return {};
    const auto reply = state_->editor->hover(utf8(pointerJson(*state_->hover, 0)));
    const auto json = QByteArray::fromRawData(reply.data(), static_cast<qsizetype>(reply.size()));
    return QJsonDocument::fromJson(json).object().value("text").toString();
}

void CodeEditorItem::hoverEnterEvent(QHoverEvent *event) { hoverMoveEvent(event); }

void CodeEditorItem::hoverMoveEvent(QHoverEvent *event) {
    state_->hover = event->position();
    if (state_->editor->pointer_move(utf8(pointerJson(*state_->hover, event->timestamp(), event->modifiers())))) refresh();
    emit hoverTextChanged();
}

void CodeEditorItem::hoverLeaveEvent(QHoverEvent *) {
    state_->hover.reset();
    if (state_->editor->pointer_leave()) refresh();
    emit hoverTextChanged();
}

void CodeEditorItem::setSource(const QString &value) {
    const bool visibleChange = source() != value && !hasActiveFocus();
    state_->editor->set_source(utf8(value.toUtf8()));
    if (visibleChange) {
        emit sourceChanged();
        refresh();
    }
}

void CodeEditorItem::setNames(const QStringList &names) {
    if (names_ == names) return;
    names_ = names;
    state_->editor->set_names(utf8(names.join(' ').toUtf8()));
    emit namesChanged();
    refresh();
}

void CodeEditorItem::setDark(bool dark) {
    if (dark_ == dark) return;
    dark_ = dark;
    refresh();
    emit darkChanged();
}

QQuickFramebufferObject::Renderer *CodeEditorItem::createRenderer() const {
    return new CodeEditorRenderer;
}

void CodeEditorItem::geometryChange(const QRectF &geometry, const QRectF &old) {
    QQuickFramebufferObject::geometryChange(geometry, old);
    if (geometry.size() != old.size()) refresh();
}

void CodeEditorItem::itemChange(ItemChange change, const ItemChangeData &data) {
    QQuickFramebufferObject::itemChange(change, data);
    if (change == ItemDevicePixelRatioHasChanged && state_) refresh();
}

void CodeEditorItem::refresh() {
    const auto scale = window() ? window()->effectiveDevicePixelRatio() : 1.0;
    const auto size = QSize(std::ceil(width() * scale), std::ceil(height() * scale));
    if (size.isEmpty()) return;
    if (!state_->motion.isActive() && state_->editor->tick().pending) state_->motion.start();
    state_->canvas = std::make_shared<rust::Box<QtCodeCanvas>>(
        state_->editor->record(size.width(), size.height(), scale, dark_));
    state_->size = size;
    update();
    emit hoverTextChanged();
    if (hasActiveFocus()) QGuiApplication::inputMethod()->update(Qt::ImQueryAll);
    if (state_->editor->changed()) {
        dirty_ = true;
        emit sourceChanged();
        emit edited(source());
    }
}

void CodeEditorItem::focusInEvent(QFocusEvent *event) {
    QQuickFramebufferObject::focusInEvent(event);
    state_->editor->focus(true);
    if (!copilotKind_.isEmpty()) state_->copilot.start();
    refresh();
}

void CodeEditorItem::focusOutEvent(QFocusEvent *event) {
    QQuickFramebufferObject::focusOutEvent(event);
    const auto previous = source();
    state_->copilot.stop();
    state_->editor->focus(false);
    refresh();
    if (source() != previous) emit sourceChanged();
    commit();
}

void CodeEditorItem::commit() {
    if (dirty_) {
        dirty_ = false;
        emit committed();
    }
}

bool CodeEditorItem::event(QEvent *event) {
    if (event->type() == QEvent::ShortcutOverride && hasActiveFocus()) {
        auto *key = static_cast<QKeyEvent *>(event);
        if (formatShortcut(key) || state_->editor->shortcut(utf8(keyJson(key)), true)) {
            event->accept();
            return true;
        }
    }
    return QQuickFramebufferObject::event(event);
}

void CodeEditorItem::keyPressEvent(QKeyEvent *event) {
    auto &editor = *state_->editor;
    if (editor.set_definition_control(definitionControl(event->modifiers()))) refresh();
    const auto extend = event->modifiers().testFlag(Qt::ShiftModifier);
    const auto control = event->modifiers().testFlag(Qt::ControlModifier);
    bool handled = true;
    if (formatShortcut(event)) {
        handled = editor.key("format", false, false);
    } else if (editor.shortcut(utf8(keyJson(event)), false)) {
        handled = true;
    } else if (event->matches(QKeySequence::Copy) || event->matches(QKeySequence::Cut)) {
        editor.copy_to_clipboard(event->matches(QKeySequence::Cut));
    } else if (event->matches(QKeySequence::Paste)) {
        editor.paste_from_clipboard();
    } else if (event->matches(QKeySequence::SelectAll)) {
        editor.key("all", false, false);
    } else if (!control && event->key() == Qt::Key_Z && event->modifiers().testFlag(Qt::AltModifier)) {
        handled = editor.key("toggle-wrap", false, false);
    } else if (event->matches(QKeySequence::Undo)) {
        editor.key("undo", false, false);
    } else if (event->matches(QKeySequence::Redo)) {
        editor.key("redo", false, false);
    } else {
        switch (event->key()) {
        case Qt::Key_Left: handled = editor.key("left", extend, control); break;
        case Qt::Key_Right: handled = editor.key("right", extend, control); break;
        case Qt::Key_Up: handled = editor.key("up", extend, false); break;
        case Qt::Key_Down: handled = editor.key("down", extend, false); break;
        case Qt::Key_Home: handled = editor.key("home", extend, false); break;
        case Qt::Key_End: handled = editor.key("end", extend, false); break;
        case Qt::Key_Backspace: handled = editor.key("backspace", false, control); break;
        case Qt::Key_Delete: handled = editor.key("delete", false, control); break;
        case Qt::Key_Return:
        case Qt::Key_Enter: handled = editor.key("newline", false, false); break;
        case Qt::Key_Tab: handled = editor.key("tab", false, false); break;
        case Qt::Key_Escape: handled = editor.key("dismiss", false, false); break;
        case Qt::Key_Space:
            if (control) { handled = editor.key("complete", false, false); break; }
            [[fallthrough]];
        case Qt::Key_Slash:
            if (control) { handled = editor.key("comment", false, false); break; }
            [[fallthrough]];
        default:
            if (!control && !event->text().isEmpty() && event->text().front().isPrint()) {
                editor.type_text(utf8(event->text().toUtf8()));
            } else {
                handled = false;
            }
        }
    }
    event->setAccepted(handled);
    if (handled) refresh();
}

void CodeEditorItem::keyReleaseEvent(QKeyEvent *event) {
    if (state_->editor->set_definition_control(definitionControl(event->modifiers()))) refresh();
    QQuickFramebufferObject::keyReleaseEvent(event);
}

void CodeEditorItem::inputMethodEvent(QInputMethodEvent *event) {
    auto &editor = *state_->editor;
    if (!event->commitString().isEmpty() || event->replacementLength() != 0) {
        editor.insert(utf8(event->commitString().toUtf8()), event->replacementStart(),
            event->replacementLength());
    }
    if (!event->preeditString().isEmpty()) {
        auto cursor = event->preeditString().size();
        for (const auto &attribute : event->attributes()) {
            if (attribute.type == QInputMethodEvent::Cursor) cursor = attribute.start;
        }
        editor.compose(utf8(event->preeditString().toUtf8()), std::max<qsizetype>(0, cursor));
    } else {
        editor.cancel_composition();
    }
    refresh();
    event->accept();
}

QVariant CodeEditorItem::inputMethodQuery(Qt::InputMethodQuery query) const {
    const auto selection = state_->editor->selection();
    switch (query) {
    case Qt::ImEnabled: return isEnabled();
    case Qt::ImCursorPosition: return static_cast<int>(selection.caret);
    case Qt::ImAnchorPosition: return static_cast<int>(selection.anchor);
    case Qt::ImSurroundingText: return qstring(state_->editor->input_text());
    case Qt::ImCurrentSelection: return qstring(state_->editor->selected_text());
    case Qt::ImCursorRectangle: {
        const auto rect = state_->editor->caret();
        return QRectF(rect[0], rect[1], rect[2], rect[3]);
    }
    default: return QQuickFramebufferObject::inputMethodQuery(query);
    }
}

void CodeEditorItem::mousePressEvent(QMouseEvent *event) {
    forceActiveFocus(Qt::MouseFocusReason);
    state_->editor->pointer_down(utf8(pointerJson(event->position(), event->timestamp(), event->modifiers())));
    refresh();
    event->accept();
}

void CodeEditorItem::mouseDoubleClickEvent(QMouseEvent *event) {
    mousePressEvent(event);
}

void CodeEditorItem::mouseMoveEvent(QMouseEvent *event) {
    if (!(event->buttons() & Qt::LeftButton)) return;
    state_->editor->pointer_move(utf8(pointerJson(event->position(), event->timestamp(), event->modifiers())));
    refresh();
    event->accept();
}

void CodeEditorItem::mouseReleaseEvent(QMouseEvent *event) {
    state_->editor->pointer_up(utf8(pointerJson(event->position(), event->timestamp(), event->modifiers())));
    refresh();
    event->accept();
}

void CodeEditorItem::mouseUngrabEvent() {
    state_->editor->pointer_cancel(utf8(pointerJson({}, 0)));
    refresh();
}

void CodeEditorItem::touchUngrabEvent() {
    if (state_->touch) {
        state_->editor->pointer_cancel(utf8(pointerJson({}, 0, {}, *state_->touch, true)));
        state_->touch.reset();
    }
}

void CodeEditorItem::touchEvent(QTouchEvent *event) {
    const auto &points = event->points();
    if (event->type() == QEvent::TouchCancel || points.size() != 1) {
        touchUngrabEvent();
        event->accept();
        return;
    }
    const auto &point = points.first();
    const auto json = pointerJson(point.position(), event->timestamp(), event->modifiers(), point.id(), true);
    if (event->type() == QEvent::TouchBegin) {
        state_->touch = point.id();
        state_->editor->pointer_down(utf8(json));
    } else if (state_->touch == point.id()) {
        if (event->type() == QEvent::TouchEnd) {
            state_->touch.reset();
            if (state_->editor->pointer_up(utf8(json))) {
                forceActiveFocus(Qt::MouseFocusReason);
                QGuiApplication::inputMethod()->show();
            }
            refresh();
        } else if (state_->editor->pointer_move(utf8(json))) {
            refresh();
        } else {
            event->ignore();
            return;
        }
    }
    event->accept();
}

void CodeEditorItem::wheelEvent(QWheelEvent *event) {
    const auto delta = event->pixelDelta().isNull() ? QPointF(event->angleDelta()) / 4.0 : QPointF(event->pixelDelta());
    const bool scrolled = state_->editor->scroll(utf8(pointerJson(-delta, event->timestamp(), event->modifiers())));
    event->setAccepted(scrolled);
    if (scrolled) refresh();
}

} // namespace shrimply
