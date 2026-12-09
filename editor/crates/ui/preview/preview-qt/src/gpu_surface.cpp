#include "gpu_surface.h"

#include <QBuffer>
#include <QByteArray>
#include <QClipboard>
#include <QColor>
#include <QCursor>
#include <QDragEnterEvent>
#include <QFileInfo>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QHoverEvent>
#include <QIcon>
#include <QImage>
#include <QImageWriter>
#include <QMimeData>
#include <QQuickItemGrabResult>
#include <QMouseEvent>
#include <QTouchEvent>
#include <QPointingDevice>
#include <QKeyEvent>
#include <QFocusEvent>
#include <QPointer>
#include <QStyleHints>
#include <QOpenGLFramebufferObject>
#include <QOpenGLFramebufferObjectFormat>
#include <QPalette>
#include <QQuickOpenGLUtils>
#include <QQuickWindow>
#include <QSGRendererInterface>
#include <QDesktopServices>
#include <QVariantMap>
#include <QWheelEvent>
#if defined(Q_OS_LINUX)
#include <QtGui/qguiapplication_platform.h>
#endif
#include <QtQml/qqml.h>

#include <cstddef>
#include <cstdint>
#include <vector>
#include <optional>
#include <utility>

struct ShrimplyPaletteColor {
    float red;
    float green;
    float blue;
    float alpha;
};

struct ShrimplyPlatformPalette {
    ShrimplyPaletteColor window_bg;
    ShrimplyPaletteColor window_fg;
    ShrimplyPaletteColor view_bg;
    ShrimplyPaletteColor view_fg;
    ShrimplyPaletteColor alternate_bg;
    ShrimplyPaletteColor button_bg;
    ShrimplyPaletteColor button_fg;
    ShrimplyPaletteColor border;
    ShrimplyPaletteColor accent_bg;
    ShrimplyPaletteColor accent_fg;
};

constexpr std::size_t PLATFORM_PALETTE_COLOR_COUNT = 10;
static_assert(sizeof(ShrimplyPlatformPalette)
              == sizeof(ShrimplyPaletteColor) * PLATFORM_PALETTE_COLOR_COUNT);

extern "C" void shrimply_qt_set_platform_palette(const ShrimplyPlatformPalette *palette);
extern "C" bool shrimply_qt_render_timeline(std::uint32_t width, std::uint32_t height,
                                             float scale, float red, float green,
                                             float blue, float alpha, bool dark,
                                             std::uintptr_t native_window, bool force_redraw);
extern "C" bool shrimply_qt_render_preview(std::uint32_t width, std::uint32_t height,
                                            float scale, float red, float green,
                                            float blue, float alpha, bool dark,
                                            bool fullscreen, bool scopes_visible);
extern "C" bool shrimply_qt_render_scope(std::uint32_t width, std::uint32_t height,
                                         float scale, bool dark);
extern "C" void shrimply_qt_select_scope(std::int32_t tag);
extern "C" bool shrimply_qt_scope_hover(float offset, float height, bool inside);
extern "C" bool shrimply_qt_scope_input(float offset, float height, bool click, bool lines);
extern "C" bool shrimply_qt_scope_needs_render();
extern "C" bool shrimply_qt_render_audio_meter(std::uint32_t width, std::uint32_t height,
                                                float scale, bool dark);
struct ShrimplyTouchPoint {
    std::int32_t id;
    float x;
    float y;
    std::uint32_t phase;
};
static_assert(sizeof(ShrimplyTouchPoint) == 16);
extern "C" void shrimply_qt_timeline_touch(const ShrimplyTouchPoint *points, std::size_t count);
extern "C" void shrimply_qt_timeline_cancel_input();
extern "C" void shrimply_qt_timeline_pointer_move(float x, float y, bool control, bool shift);
extern "C" std::uint8_t shrimply_qt_timeline_pointer_cursor();
extern "C" void shrimply_qt_timeline_pointer_leave();
extern "C" void shrimply_qt_timeline_pointer_press(std::uint8_t button, float x, float y,
                                                     bool control, bool shift);
extern "C" void shrimply_qt_timeline_pointer_release(std::uint8_t button, float x, float y,
                                                       bool control, bool shift);
extern "C" void shrimply_qt_timeline_scroll(float dx, float dy, bool control, bool shift);
extern "C" bool shrimply_qt_timeline_take_context_menu(float *position);
extern "C" bool shrimply_qt_timeline_take_track_add_menu();
extern "C" bool shrimply_qt_timeline_track_add_menu_bottom_sheet();
extern "C" bool shrimply_qt_timeline_take_error();
extern "C" float shrimply_qt_timeline_track_add_menu_x();
extern "C" float shrimply_qt_timeline_track_add_menu_y();
extern "C" std::size_t shrimply_qt_timeline_track_add_menu_count();
extern "C" std::uint8_t shrimply_qt_timeline_track_add_menu_kind(std::size_t index);
extern "C" std::size_t shrimply_qt_timeline_track_add_menu_label(std::size_t index,
                                                                   std::uint8_t *output,
                                                                   std::size_t capacity);
extern "C" std::size_t shrimply_qt_timeline_track_add_menu_icon(std::size_t index,
                                                                  std::uint8_t *output,
                                                                  std::size_t capacity);
extern "C" bool shrimply_qt_timeline_activate_track_add_menu_item(std::size_t index);
extern "C" std::uint8_t shrimply_qt_timeline_external_drop(std::uint8_t kind,
    const std::uint8_t *payload, std::size_t length, float x, float y, bool commit);
extern "C" std::uint8_t shrimply_qt_timeline_import_track_file(const std::uint8_t *path,
                                                                 std::size_t length);
extern "C" bool shrimply_qt_timeline_confirm_track_remux(bool remux);
extern "C" bool shrimply_qt_timeline_take_source_deletion();
extern "C" std::size_t shrimply_qt_timeline_source_deletion_path(std::uint8_t *output,
                                                                std::size_t capacity);
extern "C" bool shrimply_qt_timeline_confirm_source_deletion(bool remove);
extern "C" std::size_t shrimply_qt_timeline_prepare_context_menu(float x, float y);
extern "C" std::size_t shrimply_qt_timeline_context_menu_count();
extern "C" std::uint8_t shrimply_qt_timeline_context_menu_kind(std::size_t index);
extern "C" bool shrimply_qt_timeline_context_menu_enabled(std::size_t index);
extern "C" std::int8_t shrimply_qt_timeline_context_menu_checked(std::size_t index);
extern "C" double shrimply_qt_timeline_tools_progress();
extern "C" double shrimply_qt_timeline_audio_monitor_progress();
extern "C" double shrimply_qt_timeline_context_menu_value(std::size_t index);
extern "C" double shrimply_qt_timeline_context_menu_minimum(std::size_t index);
extern "C" double shrimply_qt_timeline_context_menu_maximum(std::size_t index);
extern "C" double shrimply_qt_timeline_context_menu_step(std::size_t index);
extern "C" void shrimply_qt_timeline_set_context_menu_control(std::size_t index, double value);
extern "C" bool shrimply_qt_preview_copy_shortcut(std::uint32_t key, std::uint32_t modifiers);
extern "C" std::int32_t shrimply_qt_timeline_context_frame_width();
extern "C" std::int32_t shrimply_qt_timeline_context_frame_height();
extern "C" std::size_t shrimply_qt_timeline_copy_context_frame(std::uint8_t *output,
                                                                std::size_t capacity);
extern "C" std::size_t shrimply_qt_timeline_context_action_error(std::uint8_t *output,
                                                                  std::size_t capacity);
extern "C" std::size_t shrimply_qt_timeline_context_open_path(std::uint8_t *output,
                                                               std::size_t capacity);
extern "C" std::size_t shrimply_qt_timeline_context_delete_clip_count();
extern "C" void shrimply_qt_timeline_delete_context_folded_track();
extern "C" std::size_t shrimply_qt_timeline_clipboard_marker(std::uint8_t *output,
                                                              std::size_t capacity);
extern "C" void shrimply_qt_timeline_paste_clipboard_text(const std::uint8_t *text,
                                                           std::size_t length);
#if defined(Q_OS_WINDOWS)
extern "C" bool shrimply_qt_timeline_begin_pointer_lock(float scale);
#else
extern "C" bool shrimply_qt_timeline_begin_pointer_lock(void *display, void *surface,
                                                          void *seat);
#endif
extern "C" void shrimply_qt_timeline_relative_motion(float x, float y);
extern "C" void shrimply_qt_timeline_end_pointer_lock(bool control, bool shift);
extern "C" bool shrimply_qt_preview_keyboard(float width, float height, std::uint32_t key,
    const std::uint8_t *text, std::size_t length, bool pressed, bool repeat,
    bool control, bool shift, bool alt, bool meta);
extern "C" void shrimply_qt_preview_pointer_move(float width, float height, float x, float y,
                                                    bool control, bool shift, bool alt);
extern "C" std::uint8_t shrimply_qt_preview_pointer_cursor();
extern "C" void shrimply_qt_preview_pointer_leave();
extern "C" bool shrimply_qt_preview_pointer_press(float width, float height, float x, float y,
                                                     bool control, bool shift, bool alt, std::uint32_t click_count);
extern "C" void shrimply_qt_preview_pointer_release(float width, float height, float x, float y,
                                                       bool control, bool shift, bool alt);
extern "C" void shrimply_qt_preview_pointer_cancel();
enum PreviewNavigationPhase : std::uint8_t { PreviewPanBegin, PreviewPanEnd, PreviewZoom };
constexpr float PreviewScrollPixelsPerStep = 120.0f;
extern "C" bool shrimply_qt_preview_navigation(float width, float height, float x, float y, std::uint8_t phase, float steps);
extern "C" std::uint8_t shrimply_qt_preview_text_state();
extern "C" void shrimply_qt_preview_set_text_enabled(bool enabled);
extern "C" bool shrimply_qt_preview_text_context(float width, float height, float x, float y);
extern "C" std::size_t shrimply_qt_preview_selected_text(std::uint8_t *output, std::size_t capacity);
extern "C" bool shrimply_qt_preview_create_text_selection();
extern "C" bool shrimply_qt_preview_guides_visible();
extern "C" void shrimply_qt_preview_set_guides_visible(bool visible);
extern "C" bool shrimply_qt_preview_pen_tool_active();
extern "C" bool shrimply_qt_preview_fill_tool_active();
extern "C" bool shrimply_qt_preview_transform_tool_active();
extern "C" bool shrimply_qt_preview_eraser_tool_active();
extern "C" void shrimply_qt_preview_select_pen_tool();
extern "C" void shrimply_qt_preview_select_fill_tool();
extern "C" void shrimply_qt_preview_select_transform_tool();
extern "C" void shrimply_qt_preview_set_eraser_tool_active(bool active);

namespace {
enum class TrackFileImportResult : std::uint8_t {
    Error,
    Started,
    ConfirmRemux,
};

enum class DragContentKind : std::uint8_t { Unsupported, ProjectFiles, LocalFiles, Text, Image, Mask };

struct DragContent {
    DragContentKind kind = DragContentKind::Unsupported;
    QByteArray payload;

    std::uint8_t route(QPointF position, bool commit = false) const {
        return shrimply_qt_timeline_external_drop(static_cast<std::uint8_t>(kind),
            reinterpret_cast<const std::uint8_t *>(payload.constData()),
            static_cast<std::size_t>(payload.size()), static_cast<float>(position.x()),
            static_cast<float>(position.y()), commit);
    }
};

DragContent drag_content(const QDropEvent &event, bool commit) {
    if (!event.mimeData() || !event.possibleActions().testFlag(Qt::CopyAction)) {
        return {};
    }
    const auto &mime = *event.mimeData();
    const auto projectMime = QStringLiteral("application/x-shrimply-project-file");
    if (mime.hasFormat(projectMime)) {
        return {DragContentKind::ProjectFiles, mime.data(projectMime)};
    }
    const auto maskMime = QStringLiteral("application/x-shrimply-mask-modifier");
    if (mime.hasFormat(maskMime)) {
        return {DragContentKind::Mask, mime.data(maskMime)};
    }
    const auto urls = mime.urls();
    QByteArray paths;
    for (const auto &url : urls) {
        if (url.isLocalFile()) {
            if (!paths.isEmpty()) paths.append('\0');
            paths.append(url.toLocalFile().toUtf8());
        }
    }
    if (!paths.isEmpty()) {
        return {DragContentKind::LocalFiles, std::move(paths)};
    }
    if (mime.hasImage()) {
        QByteArray png;
        if (commit) {
            QBuffer buffer(&png);
            if (!buffer.open(QIODevice::WriteOnly)
                || !qvariant_cast<QImage>(mime.imageData()).save(&buffer, "PNG")) {
                return {};
            }
        }
        return {DragContentKind::Image, std::move(png)};
    }
    if (!urls.isEmpty()) {
        return {DragContentKind::Text, urls.first().toEncoded()};
    }
    if (mime.hasText()) {
        return {DragContentKind::Text, mime.text().toUtf8()};
    }
    return {};
}

QOpenGLFramebufferObject *make_fbo(const QSize &size) {
    QOpenGLFramebufferObjectFormat format;
    format.setAttachment(QOpenGLFramebufferObject::NoAttachment);
    format.setSamples(0);
    return new QOpenGLFramebufferObject(size, format);
}

bool dark_palette() {
    const QColor window = QGuiApplication::palette().color(QPalette::Window);
    return window.lightnessF() < 0.5;
}

ShrimplyPaletteColor palette_color(const QPalette &palette, QPalette::ColorRole role) {
    const QColor color = palette.color(role);
    return {color.redF(), color.greenF(), color.blueF(), color.alphaF()};
}

ShrimplyPlatformPalette platform_palette() {
    const QPalette palette = QGuiApplication::palette();
    return {
        palette_color(palette, QPalette::Window),
        palette_color(palette, QPalette::WindowText),
        palette_color(palette, QPalette::Base),
        palette_color(palette, QPalette::Text),
        palette_color(palette, QPalette::AlternateBase),
        palette_color(palette, QPalette::Button),
        palette_color(palette, QPalette::ButtonText),
        palette_color(palette, QPalette::Mid),
        palette_color(palette, QPalette::Highlight),
        palette_color(palette, QPalette::HighlightedText),
    };
}

QImage context_frame_image() {
    const int width = shrimply_qt_timeline_context_frame_width();
    const int height = shrimply_qt_timeline_context_frame_height();
    const std::size_t length = shrimply_qt_timeline_copy_context_frame(nullptr, 0);
    if (width <= 0 || height <= 0 || length != static_cast<std::size_t>(width) * height * 4) {
        return {};
    }
    QByteArray pixels(static_cast<qsizetype>(length), Qt::Uninitialized);
    if (shrimply_qt_timeline_copy_context_frame(
            reinterpret_cast<std::uint8_t *>(pixels.data()), length) != length) {
        return {};
    }
    return QImage(reinterpret_cast<const uchar *>(pixels.constData()), width, height,
                  width * 4, QImage::Format_RGBA8888).copy();
}

QString context_action_error() {
    const std::size_t length = shrimply_qt_timeline_context_action_error(nullptr, 0);
    QByteArray message(static_cast<qsizetype>(length + 1), Qt::Uninitialized);
    shrimply_qt_timeline_context_action_error(
        reinterpret_cast<std::uint8_t *>(message.data()), static_cast<std::size_t>(message.size()));
    return QString::fromUtf8(message.constData());
}

QString context_open_path() {
    const std::size_t length = shrimply_qt_timeline_context_open_path(nullptr, 0);
    QByteArray path(static_cast<qsizetype>(length + 1), Qt::Uninitialized);
    shrimply_qt_timeline_context_open_path(
        reinterpret_cast<std::uint8_t *>(path.data()), static_cast<std::size_t>(path.size()));
    return QString::fromUtf8(path.constData());
}

QString timeline_clipboard_marker() {
    const std::size_t length = shrimply_qt_timeline_clipboard_marker(nullptr, 0);
    QByteArray marker(static_cast<qsizetype>(length + 1), Qt::Uninitialized);
    shrimply_qt_timeline_clipboard_marker(
        reinterpret_cast<std::uint8_t *>(marker.data()), static_cast<std::size_t>(marker.size()));
    return QString::fromUtf8(marker.constData());
}

class TimelineRenderer final : public QQuickFramebufferObject::Renderer {
public:
    QOpenGLFramebufferObject *createFramebufferObject(const QSize &size) override {
        surface_invalidated_ = true;
        return make_fbo(size);
    }

    void synchronize(QQuickFramebufferObject *item) override {
        surface_ = static_cast<shrimply::TimelineSurface *>(item);
        scale_ = item->window() ? item->window()->effectiveDevicePixelRatio() : 1.0f;
#if defined(Q_OS_WINDOWS)
        native_window_ = item->window() ? static_cast<std::uintptr_t>(item->window()->winId()) : 0;
#endif
    }

    void render() override {
        const QSize size = framebufferObject()->size();
        const qint64 palette_key = QGuiApplication::palette().cacheKey();
        const bool force_redraw = std::exchange(surface_invalidated_, false) || palette_key != palette_key_;
        palette_key_ = palette_key;
        const ShrimplyPlatformPalette palette = platform_palette();
        shrimply_qt_set_platform_palette(&palette);
        if (!shrimply_qt_render_timeline(
                static_cast<std::uint32_t>(size.width()),
                static_cast<std::uint32_t>(size.height()), scale_,
                palette.accent_bg.red, palette.accent_bg.green,
                palette.accent_bg.blue, palette.accent_bg.alpha,
                dark_palette(), native_window_, force_redraw)) {
            qFatal("Shrimply could not draw the timeline");
        }
        const std::pair progress{shrimply_qt_timeline_tools_progress(), shrimply_qt_timeline_audio_monitor_progress()};
        if (progress_ != progress) {
            progress_ = progress;
            const QPointer<shrimply::TimelineSurface> surface = surface_;
            QMetaObject::invokeMethod(surface_, [surface, progress]() {
                if (surface) surface->setTimelineLayoutProgress(progress.first, progress.second);
            }, Qt::QueuedConnection);
        }
        float context_position[3];
        if (shrimply_qt_timeline_take_context_menu(context_position)) {
            const QPointF point(context_position[0], context_position[1]);
            const bool bottom_sheet = context_position[2] != 0;
            const QPointer<shrimply::TimelineSurface> surface = surface_;
            QMetaObject::invokeMethod(surface_, [surface, point, bottom_sheet]() {
                if (surface) {
                    emit surface->contextMenuItemsChanged();
                    emit surface->contextMenuRequested(point.x(), point.y(), bottom_sheet);
                }
            }, Qt::QueuedConnection);
        }
        if (shrimply_qt_timeline_take_track_add_menu()) {
            const QPointer<shrimply::TimelineSurface> surface = surface_;
            QMetaObject::invokeMethod(
                surface_,
                [surface]() {
                    if (surface) {
                        surface->presentTrackAddMenu();
                    }
                },
                Qt::QueuedConnection);
        }
        if (shrimply_qt_timeline_take_error()) {
            const QPointer<shrimply::TimelineSurface> surface = surface_;
            QMetaObject::invokeMethod(
                surface_,
                [surface]() {
                    if (surface) {
                        surface->presentTimelineError();
                    }
                },
                Qt::QueuedConnection);
        }
        if (shrimply_qt_timeline_take_source_deletion()) {
            const std::size_t length = shrimply_qt_timeline_source_deletion_path(nullptr, 0);
            QByteArray buffer(static_cast<qsizetype>(length + 1), Qt::Uninitialized);
            shrimply_qt_timeline_source_deletion_path(
                reinterpret_cast<std::uint8_t *>(buffer.data()), static_cast<std::size_t>(buffer.size()));
            const QString path = QString::fromUtf8(buffer.constData());
            const QPointer<shrimply::TimelineSurface> surface = surface_;
            QMetaObject::invokeMethod(
                surface_,
                [surface, path]() {
                    if (surface) {
                        emit surface->sourceDeletionRequested(path);
                    }
                },
                Qt::QueuedConnection);
        }
        QQuickOpenGLUtils::resetOpenGLState();
        update();
    }

private:
    QPointer<shrimply::TimelineSurface> surface_;
    std::optional<std::pair<double, double>> progress_;
    bool surface_invalidated_ = true;
    qint64 palette_key_ = 0;
    float scale_ = 1.0f;
    std::uintptr_t native_window_ = 0;
};

class PreviewRenderer final : public QQuickFramebufferObject::Renderer {
public:
    QOpenGLFramebufferObject *createFramebufferObject(const QSize &size) override {
        return make_fbo(size);
    }

    void synchronize(QQuickFramebufferObject *item) override {
        scale_ = item->window() ? item->window()->effectiveDevicePixelRatio() : 1.0f;
        surface_ = static_cast<shrimply::PreviewSurface *>(item);
        fullscreen_ = surface_->fullscreenPreview();
        scopes_ = surface_->scopes();
        scopes_visible_ = scopes_ && scopes_->isVisible();
    }

    void render() override {
        const QSize size = framebufferObject()->size();
        const ShrimplyPlatformPalette palette = platform_palette();
        shrimply_qt_set_platform_palette(&palette);
        const bool dark = dark_palette();
        if (!shrimply_qt_render_preview(
                static_cast<std::uint32_t>(size.width()),
                static_cast<std::uint32_t>(size.height()), scale_,
                palette.window_bg.red, palette.window_bg.green, palette.window_bg.blue,
                palette.window_bg.alpha, dark, fullscreen_, scopes_visible_)) {
            qFatal("Shrimply could not draw the preview");
        }
        QQuickOpenGLUtils::resetOpenGLState();
        if (scopes_ && scopes_visible_ && (scope_dark_ != dark || shrimply_qt_scope_needs_render())) {
            scopes_->update();
        }
        scope_dark_ = dark;
        const auto text = shrimply_qt_preview_text_state();
        if (surface_ && text != text_state_) {
            text_state_ = text;
            QMetaObject::invokeMethod(surface_.data(), &shrimply::PreviewSurface::textSelectionChanged, Qt::QueuedConnection);
        }
        update();
    }

private:
    QPointer<shrimply::PreviewSurface> surface_;
    QPointer<QQuickItem> scopes_;
    std::uint8_t text_state_ = 0;
    float scale_ = 1.0f;
    bool fullscreen_ = false;
    bool scopes_visible_ = false;
    bool scope_dark_ = false;
};

class ScopeRenderer final : public QQuickFramebufferObject::Renderer {
public:
    QOpenGLFramebufferObject *createFramebufferObject(const QSize &size) override {
        return make_fbo(size);
    }

    void synchronize(QQuickFramebufferObject *item) override {
        scale_ = item->window() ? item->window()->effectiveDevicePixelRatio() : 1.0f;
    }

    void render() override {
        const QSize size = framebufferObject()->size();
        if (!shrimply_qt_render_scope(size.width(), size.height(), scale_, dark_palette())) {
            qFatal("Shrimply could not draw the scopes");
        }
        QQuickOpenGLUtils::resetOpenGLState();
    }

private:
    float scale_ = 1.0f;
};

class AudioMeterRenderer final : public QQuickFramebufferObject::Renderer {
public:
    QOpenGLFramebufferObject *createFramebufferObject(const QSize &size) override {
        return make_fbo(size);
    }

    void synchronize(QQuickFramebufferObject *item) override {
        scale_ = item->window() ? item->window()->effectiveDevicePixelRatio() : 1.0f;
    }

    void render() override {
        const QSize size = framebufferObject()->size();
        const ShrimplyPlatformPalette palette = platform_palette();
        shrimply_qt_set_platform_palette(&palette);
        if (!shrimply_qt_render_audio_meter(
                static_cast<std::uint32_t>(size.width()),
                static_cast<std::uint32_t>(size.height()), scale_,
                dark_palette())) {
            qFatal("Shrimply could not draw the audio meter");
        }
        QQuickOpenGLUtils::resetOpenGLState();
        update();
    }

private:
    float scale_ = 1.0f;
};

void modifiers(const QInputEvent *event, bool &control, bool &shift) {
    control = event->modifiers().testFlag(Qt::ControlModifier);
    shift = event->modifiers().testFlag(Qt::ShiftModifier);
}

std::uint8_t pointer_button(Qt::MouseButton button) {
    return button == Qt::MiddleButton ? 1 : 0;
}

void update_timeline_cursor(QQuickItem *item) {
    switch (shrimply_qt_timeline_pointer_cursor()) {
    case 1:
    case 2:
    case 3:
        item->setCursor(QCursor(Qt::SizeHorCursor));
        break;
    case 4:
        item->setCursor(QCursor(Qt::CrossCursor));
        break;
    default:
        item->unsetCursor();
    }
}

void update_preview_cursor(QQuickItem *item) {
    switch (shrimply_qt_preview_pointer_cursor()) {
    case 1:
        item->setCursor(QCursor(Qt::SizeHorCursor));
        break;
    case 2:
        item->setCursor(QCursor(Qt::SizeVerCursor));
        break;
    case 3:
        item->setCursor(QCursor(Qt::PointingHandCursor));
        break;
    case 4:
        item->setCursor(QCursor(Qt::CrossCursor));
        break;
    case 5:
        item->setCursor(QCursor(Qt::SizeAllCursor));
        break;
    case 6:
        item->setCursor(QCursor(Qt::OpenHandCursor));
        break;
    case 7:
        item->setCursor(QCursor(Qt::ClosedHandCursor));
        break;
    case 8:
        item->setCursor(QCursor(Qt::IBeamCursor));
        break;
    case 9:
        item->setCursor(QCursor(Qt::SizeHorCursor));
        break;
    case 10:
        item->setCursor(QCursor(Qt::SizeVerCursor));
        break;
    case 11:
        item->setCursor(QCursor(Qt::SizeFDiagCursor));
        break;
    case 12:
        item->setCursor(QCursor(Qt::SizeBDiagCursor));
        break;
    case 13:
        item->setCursor(QCursor(Qt::BlankCursor));
        break;
    default:
        item->unsetCursor();
    }
}

bool preview_keyboard(shrimply::PreviewSurface *surface, QKeyEvent *event, bool pressed) {
    const QByteArray text = event->text().toUtf8();
    const auto modifiers = event->modifiers();
    const bool handled = shrimply_qt_preview_keyboard(surface->width(), surface->height(), event->key(),
        reinterpret_cast<const std::uint8_t *>(text.constData()), text.size(),
        pressed, event->isAutoRepeat(), modifiers.testFlag(Qt::ControlModifier),
        modifiers.testFlag(Qt::ShiftModifier), modifiers.testFlag(Qt::AltModifier),
        modifiers.testFlag(Qt::MetaModifier));
    if (handled) {
        update_preview_cursor(surface);
        emit surface->paintToolChanged();
        event->accept();
        surface->update();
    }
    return handled;
}

} // namespace

namespace shrimply {

void force_opengl() {
    qputenv("QSG_RENDER_LOOP", "basic");
    QQuickWindow::setGraphicsApi(QSGRendererInterface::OpenGL);
}

QString fixed_font_family() {
    return QFontDatabase::systemFont(QFontDatabase::FixedFont).family();
}

void register_gpu_surfaces() {
    qmlRegisterType<TimelineSurface>("dev.shrimply.editor", 1, 0, "TimelineSurface");
    qmlRegisterType<PreviewSurface>("dev.shrimply.editor", 1, 0, "PreviewSurface");
    qmlRegisterType<ScopeSurface>("dev.shrimply.editor", 1, 0, "ScopeSurface");
    qmlRegisterType<AudioMeterSurface>("dev.shrimply.editor", 1, 0, "AudioMeterSurface");
}

TimelineSurface::TimelineSurface(QQuickItem *parent) : QQuickFramebufferObject(parent) {
    setMirrorVertically(true);
    setFlag(ItemAcceptsDrops);
    setAcceptedMouseButtons(Qt::LeftButton | Qt::MiddleButton | Qt::RightButton);
    setAcceptHoverEvents(true);
    setAcceptTouchEvents(true);
}

QQuickFramebufferObject::Renderer *TimelineSurface::createRenderer() const {
    return new TimelineRenderer();
}

void TimelineSurface::setTimelineLayoutProgress(qreal tools, qreal monitor) {
    if (tools_progress_ == tools && audio_monitor_progress_ == monitor) return;
    tools_progress_ = tools;
    audio_monitor_progress_ = monitor;
    emit timelineLayoutChanged();
}

QVariantList TimelineSurface::contextMenuItems() const {
    QVariantList items;
    const std::size_t count = shrimply_qt_timeline_context_menu_count();
    for (std::size_t index = 0; index < count; ++index) {
        const auto text = timeline_context_menu_text(index);
        QVariantMap item;
        item.insert(QStringLiteral("index"), static_cast<qulonglong>(index));
        item.insert(QStringLiteral("kind"), shrimply_qt_timeline_context_menu_kind(index));
        item.insert(QStringLiteral("label"),
                    QString::fromUtf8(text.label.data(),
                                      static_cast<qsizetype>(text.label.size())));
        item.insert(QStringLiteral("icon"),
                    QString::fromUtf8(text.icon.data(),
                                      static_cast<qsizetype>(text.icon.size())));
        item.insert(QStringLiteral("enabled"),
                    shrimply_qt_timeline_context_menu_enabled(index));
        const std::int8_t checked = shrimply_qt_timeline_context_menu_checked(index);
        item.insert(QStringLiteral("checkable"), checked >= 0);
        item.insert(QStringLiteral("checked"), checked == 1);
        item.insert(QStringLiteral("value"), shrimply_qt_timeline_context_menu_value(index));
        item.insert(QStringLiteral("minimum"), shrimply_qt_timeline_context_menu_minimum(index));
        item.insert(QStringLiteral("maximum"), shrimply_qt_timeline_context_menu_maximum(index));
        item.insert(QStringLiteral("step"), shrimply_qt_timeline_context_menu_step(index));
        items.append(item);
    }
    return items;
}

QVariantList TimelineSurface::trackAddMenuItems() const {
    QVariantList items;
    const std::size_t count = shrimply_qt_timeline_track_add_menu_count();
    for (std::size_t index = 0; index < count; ++index) {
        QVariantMap item;
        item.insert(QStringLiteral("index"), static_cast<qulonglong>(index));
        item.insert(QStringLiteral("kind"), shrimply_qt_timeline_track_add_menu_kind(index));
        std::uint8_t label[256];
        shrimply_qt_timeline_track_add_menu_label(index, label, sizeof(label));
        item.insert(QStringLiteral("label"),
                    QString::fromUtf8(reinterpret_cast<const char *>(label)));
        std::uint8_t icon[256];
        shrimply_qt_timeline_track_add_menu_icon(index, icon, sizeof(icon));
        item.insert(QStringLiteral("icon"),
                    QString::fromUtf8(reinterpret_cast<const char *>(icon)));
        items.append(item);
    }
    return items;
}

void TimelineSurface::presentTrackAddMenu() {
    emit trackAddMenuItemsChanged();
    emit trackAddMenuRequested(shrimply_qt_timeline_track_add_menu_x(),
                               shrimply_qt_timeline_track_add_menu_y(),
                               shrimply_qt_timeline_track_add_menu_bottom_sheet());
}

void TimelineSurface::presentTimelineError() {
    emit contextActionFailed(context_action_error());
}

void TimelineSurface::activateTrackAddMenuItem(int index) {
    if (index < 0 || index >= trackAddMenuItems().size()) {
        return;
    }
    if (shrimply_qt_timeline_activate_track_add_menu_item(static_cast<std::size_t>(index))) {
        emit trackImportRequested();
    }
    update();
}

void TimelineSurface::importTrackFile(const QUrl &url) {
    const QByteArray path = url.toLocalFile().toUtf8();
    if (path.isEmpty()) {
        emit contextActionFailed(context_action_error());
        return;
    }
    handleFileImportResult(shrimply_qt_timeline_import_track_file(
        reinterpret_cast<const std::uint8_t *>(path.constData()),
        static_cast<std::size_t>(path.size())));
    update();
}

bool TimelineSurface::handleFileImportResult(std::uint8_t rawResult) {
    const auto result = static_cast<TrackFileImportResult>(rawResult);
    if (result == TrackFileImportResult::Error) {
        emit contextActionFailed(context_action_error());
        return false;
    } else if (result == TrackFileImportResult::ConfirmRemux) {
        emit trackRemuxRequested();
    }
    return true;
}

void TimelineSurface::previewDrop(QDropEvent *event, bool entering) {
    const auto content = drag_content(*event, false);
    const bool allowed = content.route(event->position()) != 0;
    // Qt stops delivering events to items that reject drag enter until the cursor leaves.
    const bool accepted = allowed || (entering && content.kind != DragContentKind::Unsupported);
    if (accepted) {
        event->setDropAction(Qt::CopyAction);
    }
    event->setAccepted(accepted);
    update();
}

void TimelineSurface::dragEnterEvent(QDragEnterEvent *event) {
    previewDrop(event, true);
}

void TimelineSurface::dragMoveEvent(QDragMoveEvent *event) {
    previewDrop(event, false);
}

void TimelineSurface::dragLeaveEvent(QDragLeaveEvent *event) {
    DragContent{}.route({});
    event->accept();
    update();
}

void TimelineSurface::dropEvent(QDropEvent *event) {
    const auto content = drag_content(*event, true);
    const auto point = event->position();
    bool accepted = false;
    if (content.kind == DragContentKind::Unsupported) {
        content.route(point);
    } else {
        accepted = handleFileImportResult(content.route(point, true));
    }
    if (accepted) {
        event->setDropAction(Qt::CopyAction);
    }
    event->setAccepted(accepted);
    update();
}

void TimelineSurface::confirmTrackRemux(bool remux) {
    if (!shrimply_qt_timeline_confirm_track_remux(remux)) {
        emit contextActionFailed(context_action_error());
    }
    update();
}

void TimelineSurface::confirmSourceDeletion(bool remove) {
    if (!shrimply_qt_timeline_confirm_source_deletion(remove)) {
        emit contextActionFailed(context_action_error());
    }
    update();
}

void TimelineSurface::setContextMenuControl(int index, qreal value) {
    if (index < 0 || static_cast<std::size_t>(index) >= shrimply_qt_timeline_context_menu_count()) {
        return;
    }
    shrimply_qt_timeline_set_context_menu_control(static_cast<std::size_t>(index), value);
    update();
}

void TimelineSurface::activateContextMenuItem(int index) {
    if (index < 0 || static_cast<std::size_t>(index) >= shrimply_qt_timeline_context_menu_count()) {
        return;
    }
    handleActionResult(activate_timeline_context_menu_item(static_cast<std::size_t>(index)));
}

void TimelineSurface::finishClipSpeedDialog(bool apply, qreal percentage) {
    finish_clip_speed_dialog(apply, percentage);
    update();
}

void TimelineSurface::keyPressEvent(QKeyEvent *event) {
    const auto result = timeline_key(
        event->key(), event->modifiers().toInt(), event->key() == Qt::Key_Escape);
    if (result == TimelineActionResult::Unhandled) {
        event->ignore();
        return;
    }
    handleActionResult(result);
    event->accept();
}

void TimelineSurface::handleActionResult(TimelineActionResult result) {
    switch (result) {
    case TimelineActionResult::Completed:
    case TimelineActionResult::Unhandled:
        break;
    case TimelineActionResult::CopyFrame: {
        const QImage image = context_frame_image();
        if (image.isNull()) {
            emit contextActionFailed(QStringLiteral("Could not copy the selected frame."));
        } else {
            QGuiApplication::clipboard()->setImage(image);
        }
        break;
    }
    case TimelineActionResult::SaveFrame:
        emit saveFrameRequested();
        break;
    case TimelineActionResult::Error:
        emit contextActionFailed(context_action_error());
        break;
    case TimelineActionResult::ShowInFolder: {
        const QString path = context_open_path();
        if (path.isEmpty() || !QDesktopServices::openUrl(QUrl::fromLocalFile(path))) {
            emit contextActionFailed(QStringLiteral("Could not open the containing folder."));
        }
        break;
    }
    case TimelineActionResult::ConfirmDeleteTrack:
        emit deleteTrackRequested(
            static_cast<int>(shrimply_qt_timeline_context_delete_clip_count()));
        break;
    case TimelineActionResult::SetClipboardMarker:
        QGuiApplication::clipboard()->setText(timeline_clipboard_marker());
        break;
    case TimelineActionResult::PasteClipboard: {
        const QByteArray text = QGuiApplication::clipboard()->text().toUtf8();
        shrimply_qt_timeline_paste_clipboard_text(
            reinterpret_cast<const std::uint8_t *>(text.constData()),
            static_cast<std::size_t>(text.size()));
        break;
    }
    case TimelineActionResult::AdjustClipSpeed: {
        const auto values = clip_speed_dialog_values();
        const auto title = QString::fromUtf8(values.title.data(),
                                            static_cast<qsizetype>(values.title.size()));
        emit clipSpeedDialogRequested(title, values.percentage, values.minimum, values.maximum,
                                      values.step);
        break;
    }
    }
    emit contextMenuItemsChanged();
    update();
}

void TimelineSurface::deleteContextFoldedTrack() {
    shrimply_qt_timeline_delete_context_folded_track();
    update();
}

void TimelineSurface::saveContextFrame(const QUrl &url) {
    QImage image = context_frame_image();
    QString path = url.toLocalFile();
    if (image.isNull() || path.isEmpty()) {
        emit contextActionFailed(QStringLiteral("Could not save the selected frame."));
        return;
    }
    if (QFileInfo(path).suffix().compare(QStringLiteral("png"), Qt::CaseInsensitive) != 0) {
        path.append(QStringLiteral(".png"));
    }
    if (!image.save(path, "PNG")) {
        emit contextActionFailed(QStringLiteral("Could not save the selected frame."));
    }
}

void TimelineSurface::hoverMoveEvent(QHoverEvent *event) {
    if (middle_mouse_grabbed_) {
        event->accept();
        return;
    }
    bool control;
    bool shift;
    modifiers(event, control, shift);
    shrimply_qt_timeline_pointer_move(event->position().x(), event->position().y(), control, shift);
    update_timeline_cursor(this);
    update();
}

void TimelineSurface::hoverLeaveEvent(QHoverEvent *event) {
    Q_UNUSED(event);
    shrimply_qt_timeline_pointer_leave();
    unsetCursor();
    update();
}

void TimelineSurface::touchEvent(QTouchEvent *event) {
    // Indirect trackpads retain Qt's native mouse/wheel path.
    if (event->pointingDevice()->type() != QInputDevice::DeviceType::TouchScreen) {
        event->ignore();
        return;
    }
    if (event->type() == QEvent::TouchCancel) {
        shrimply_qt_timeline_cancel_input();
    } else {
        if (event->type() == QEvent::TouchBegin) forceActiveFocus(Qt::MouseFocusReason);
        std::vector<ShrimplyTouchPoint> points;
        points.reserve(event->points().size());
        for (const auto &point : event->points()) {
            const std::uint32_t phase = point.state() == QEventPoint::State::Pressed ? 0
                : point.state() == QEventPoint::State::Released ? 2 : 1;
            points.push_back({ point.id(), static_cast<float>(point.position().x()),
                static_cast<float>(point.position().y()), phase });
        }
        shrimply_qt_timeline_touch(points.data(), points.size());
    }
    // Accepting the real contacts prevents a second emulated mouse gesture.
    event->accept();
    update();
}

void TimelineSurface::touchUngrabEvent() {
    shrimply_qt_timeline_cancel_input();
    update();
}

void TimelineSurface::mousePressEvent(QMouseEvent *event) {
    forceActiveFocus(Qt::MouseFocusReason);
    if (event->button() == Qt::RightButton) {
        if (shrimply_qt_timeline_prepare_context_menu(event->position().x(),
                                                       event->position().y()) > 0) {
            emit contextMenuItemsChanged();
            emit contextMenuRequested(event->position().x(), event->position().y(), false);
            update();
        }
        event->accept();
        return;
    }
    bool control;
    bool shift;
    modifiers(event, control, shift);
    shrimply_qt_timeline_pointer_press(pointer_button(event->button()), event->position().x(),
                                       event->position().y(), control, shift);
    if (event->button() == Qt::MiddleButton) {
#if defined(Q_OS_WINDOWS)
        const float scale = window() ? static_cast<float>(window()->effectiveDevicePixelRatio())
                                     : 1.0f;
        if (shrimply_qt_timeline_begin_pointer_lock(scale)) {
            middle_cursor_origin_ = QCursor::pos();
            middle_cursor_center_ = mapToGlobal(QPointF(width() / 2.0, height() / 2.0)).toPoint();
            QCursor::setPos(middle_cursor_center_);
#else
        auto *wayland = qGuiApp->nativeInterface<QNativeInterface::QWaylandApplication>();
        void *surface = window() ? reinterpret_cast<void *>(window()->winId()) : nullptr;
        if (wayland && shrimply_qt_timeline_begin_pointer_lock(
                           wayland->display(), surface, wayland->seat())) {
#endif
            middle_mouse_grabbed_ = true;
            setKeepMouseGrab(true);
            setCursor(QCursor(Qt::BlankCursor));
        }
    }
    event->accept();
    update();
}

void TimelineSurface::mouseMoveEvent(QMouseEvent *event) {
    if (middle_mouse_grabbed_) {
#if defined(Q_OS_WINDOWS)
        const QPoint delta = event->globalPosition().toPoint() - middle_cursor_center_;
        if (!delta.isNull()) {
            shrimply_qt_timeline_relative_motion(delta.x(), delta.y());
            QCursor::setPos(middle_cursor_center_);
        }
#endif
        event->accept();
        update();
        return;
    }
    bool control;
    bool shift;
    modifiers(event, control, shift);
    shrimply_qt_timeline_pointer_move(event->position().x(), event->position().y(), control, shift);
    update_timeline_cursor(this);
    event->accept();
    update();
}

void TimelineSurface::mouseReleaseEvent(QMouseEvent *event) {
    if (event->button() == Qt::RightButton) {
        event->accept();
        return;
    }
    bool control;
    bool shift;
    modifiers(event, control, shift);
    if (event->button() == Qt::MiddleButton && middle_mouse_grabbed_) {
        shrimply_qt_timeline_end_pointer_lock(control, shift);
        middle_mouse_grabbed_ = false;
        setKeepMouseGrab(false);
        unsetCursor();
#if defined(Q_OS_WINDOWS)
        QCursor::setPos(middle_cursor_origin_);
#endif
    } else {
        shrimply_qt_timeline_pointer_release(pointer_button(event->button()),
                                             event->position().x(), event->position().y(),
                                             control, shift);
    }
    event->accept();
    update();
}

void TimelineSurface::mouseUngrabEvent() {
    if (!middle_mouse_grabbed_) {
        return;
    }
    shrimply_qt_timeline_end_pointer_lock(false, false);
    middle_mouse_grabbed_ = false;
    setKeepMouseGrab(false);
    unsetCursor();
#if defined(Q_OS_WINDOWS)
    QCursor::setPos(middle_cursor_origin_);
#endif
    update();
}

void TimelineSurface::wheelEvent(QWheelEvent *event) {
    bool control;
    bool shift;
    modifiers(event, control, shift);
    const QPointF delta = event->pixelDelta().isNull()
                              ? QPointF(event->angleDelta()) / 120.0
                              : QPointF(event->pixelDelta()) / 120.0;
    shrimply_qt_timeline_scroll(-delta.x(), -delta.y(), control, shift);
    event->accept();
    update();
}

PreviewSurface::PreviewSurface(QQuickItem *parent) : QQuickFramebufferObject(parent) {
    setMirrorVertically(true);
    setAcceptedMouseButtons(Qt::LeftButton | Qt::MiddleButton);
    setAcceptHoverEvents(true);
    setActiveFocusOnTab(true);
}

QQuickFramebufferObject::Renderer *PreviewSurface::createRenderer() const {
    return new PreviewRenderer();
}

bool PreviewSurface::textSelectionAvailable() const {
    return shrimply_qt_preview_text_state() & 1;
}

bool PreviewSurface::textSelectionEnabled() const {
    return shrimply_qt_preview_text_state() & 2;
}

void PreviewSurface::setTextSelectionEnabled(bool enabled) {
    shrimply_qt_preview_set_text_enabled(enabled);
    update();
}

bool PreviewSurface::recognizingText() const {
    return shrimply_qt_preview_text_state() & 4;
}

bool PreviewSurface::selectTextContext(float x, float y) {
    return shrimply_qt_preview_text_context(width(), height(), x, y);
}

bool PreviewSurface::copySelectedText() {
    const auto length = shrimply_qt_preview_selected_text(nullptr, 0);
    if (!length) {
        return false;
    }
    QByteArray text(static_cast<qsizetype>(length), Qt::Uninitialized);
    if (shrimply_qt_preview_selected_text(reinterpret_cast<std::uint8_t *>(text.data()), length) != length) {
        return false;
    }
    QGuiApplication::clipboard()->setText(QString::fromUtf8(text));
    return true;
}

void PreviewSurface::createTextSelection() {
    if (!shrimply_qt_preview_create_text_selection()) {
        emit previewImageCaptureFailed(context_action_error());
    }
    update();
}

bool PreviewSurface::guidesVisible() const {
    return shrimply_qt_preview_guides_visible();
}

void PreviewSurface::setGuidesVisible(bool visible) {
    if (guidesVisible() == visible) {
        return;
    }
    shrimply_qt_preview_set_guides_visible(visible);
    emit guidesVisibleChanged();
    update();
}

bool PreviewSurface::fullscreenPreview() const {
    return fullscreen_preview_;
}

void PreviewSurface::setFullscreenPreview(bool fullscreen) {
    if (fullscreen_preview_ == fullscreen) {
        return;
    }
    fullscreen_preview_ = fullscreen;
    emit fullscreenPreviewChanged();
    update();
}

bool PreviewSurface::penToolActive() const {
    return shrimply_qt_preview_pen_tool_active();
}

bool PreviewSurface::fillToolActive() const {
    return shrimply_qt_preview_fill_tool_active();
}

bool PreviewSurface::transformToolActive() const {
    return shrimply_qt_preview_transform_tool_active();
}

bool PreviewSurface::eraserToolActive() const {
    return shrimply_qt_preview_eraser_tool_active();
}

void PreviewSurface::setEraserToolActive(bool active) {
    if (eraserToolActive() == active) {
        return;
    }
    shrimply_qt_preview_set_eraser_tool_active(active);
    emit paintToolChanged();
    update();
}

void PreviewSurface::selectPenTool() {
    shrimply_qt_preview_select_pen_tool();
    emit paintToolChanged();
    update();
}

void PreviewSurface::selectFillTool() {
    shrimply_qt_preview_select_fill_tool();
    emit paintToolChanged();
    update();
}

void PreviewSurface::selectTransformTool() {
    shrimply_qt_preview_select_transform_tool();
    emit paintToolChanged();
    update();
}

void PreviewSurface::cancelPointerInput() {
    mouseUngrabEvent();
}

void PreviewSurface::captureContextImage(bool save) {
    const auto grab = grabToImage();
    if (!grab) {
        emit previewImageCaptureFailed(QString());
        return;
    }
    connect(grab.data(), &QQuickItemGrabResult::ready, this, [this, grab, save]() {
        const QImage image = grab->image();
        if (image.isNull()) {
            emit previewImageCaptureFailed(QString());
        } else if (save) {
            captured_image_ = image;
            emit previewImageSaveRequested();
        } else {
            QGuiApplication::clipboard()->setImage(image);
        }
    }, Qt::SingleShotConnection);
}

void PreviewSurface::saveCapturedImage(const QUrl &destination) {
    QImage image = std::exchange(captured_image_, QImage());
    if (destination.isEmpty()) return;
    QImageWriter writer(destination.toLocalFile(), "png");
    if (!writer.write(image)) emit previewImageCaptureFailed(writer.errorString());
}

void PreviewSurface::hoverMoveEvent(QHoverEvent *event) {
    const auto modifiers = event->modifiers();
    shrimply_qt_preview_pointer_move(width(), height(), event->position().x(),
                                     event->position().y(),
                                     modifiers.testFlag(Qt::ControlModifier),
                                     modifiers.testFlag(Qt::ShiftModifier),
                                     modifiers.testFlag(Qt::AltModifier));
    update_preview_cursor(this);
    event->accept();
    update();
}

void PreviewSurface::hoverLeaveEvent(QHoverEvent *event) {
    shrimply_qt_preview_pointer_leave();
    update_preview_cursor(this);
    event->accept();
    update();
}

void PreviewSurface::mousePressEvent(QMouseEvent *event) {
    if (event->button() == Qt::MiddleButton) {
        if (!shrimply_qt_preview_navigation(width(), height(), event->position().x(), event->position().y(), PreviewPanBegin, 0.0f)) {
            event->ignore();
            return;
        }
        forceActiveFocus(Qt::MouseFocusReason);
        setKeepMouseGrab(true);
        update_preview_cursor(this);
        event->accept();
        update();
        return;
    }
    const auto *hints = QGuiApplication::styleHints();
    const auto distance = (event->position() - last_click_position_).manhattanLength();
    if (event->timestamp() - last_click_time_ <= static_cast<std::uint64_t>(hints->mouseDoubleClickInterval()) &&
        distance <= hints->mouseDoubleClickDistance()) {
        click_count_ = click_count_ >= 3 ? 1 : click_count_ + 1;
    } else {
        click_count_ = 1;
    }
    last_click_time_ = event->timestamp();
    last_click_position_ = event->position();
    const auto modifiers = event->modifiers();
    if (event->button() != Qt::LeftButton ||
        !shrimply_qt_preview_pointer_press(width(), height(), event->position().x(),
                                           event->position().y(),
                                           modifiers.testFlag(Qt::ControlModifier),
                                           modifiers.testFlag(Qt::ShiftModifier),
                                           modifiers.testFlag(Qt::AltModifier), click_count_)) {
        event->ignore();
        return;
    }
    forceActiveFocus(Qt::MouseFocusReason);
    setKeepMouseGrab(true);
    update_preview_cursor(this);
    event->accept();
    update();
}

void PreviewSurface::mouseDoubleClickEvent(QMouseEvent *event) {
    mousePressEvent(event);
}

void PreviewSurface::mouseMoveEvent(QMouseEvent *event) {
    const auto modifiers = event->modifiers();
    shrimply_qt_preview_pointer_move(width(), height(), event->position().x(),
                                     event->position().y(),
                                     modifiers.testFlag(Qt::ControlModifier),
                                     modifiers.testFlag(Qt::ShiftModifier),
                                     modifiers.testFlag(Qt::AltModifier));
    update_preview_cursor(this);
    event->accept();
    update();
}

void PreviewSurface::mouseReleaseEvent(QMouseEvent *event) {
    if (event->button() == Qt::MiddleButton) {
        shrimply_qt_preview_navigation(width(), height(), event->position().x(), event->position().y(), PreviewPanEnd, 0.0f);
        setKeepMouseGrab(false);
        update_preview_cursor(this);
        event->accept();
        update();
        return;
    }
    if (event->button() != Qt::LeftButton) {
        event->ignore();
        return;
    }
    const auto modifiers = event->modifiers();
    shrimply_qt_preview_pointer_release(width(), height(), event->position().x(),
                                        event->position().y(),
                                        modifiers.testFlag(Qt::ControlModifier),
                                        modifiers.testFlag(Qt::ShiftModifier),
                                        modifiers.testFlag(Qt::AltModifier));
    setKeepMouseGrab(false);
    update_preview_cursor(this);
    event->accept();
    update();
}

void PreviewSurface::wheelEvent(QWheelEvent *event) {
    const float delta = event->pixelDelta().isNull() ? event->angleDelta().y() : event->pixelDelta().y();
    if (!shrimply_qt_preview_navigation(width(), height(), event->position().x(), event->position().y(), PreviewZoom, -delta / PreviewScrollPixelsPerStep)) {
        event->ignore();
        return;
    }
    update_preview_cursor(this);
    event->accept();
    update();
}

void PreviewSurface::keyPressEvent(QKeyEvent *event) {
    if (shrimply_qt_preview_copy_shortcut(event->key(), event->modifiers().toInt()) && copySelectedText()) {
        event->accept();
        return;
    }
    if (!preview_keyboard(this, event, true)) QQuickFramebufferObject::keyPressEvent(event);
}

void PreviewSurface::keyReleaseEvent(QKeyEvent *event) {
    if (!preview_keyboard(this, event, false)) QQuickFramebufferObject::keyReleaseEvent(event);
}

void PreviewSurface::focusOutEvent(QFocusEvent *event) {
    cancelPointerInput();
    QQuickFramebufferObject::focusOutEvent(event);
}

void PreviewSurface::mouseUngrabEvent() {
    shrimply_qt_preview_pointer_cancel();
    setKeepMouseGrab(false);
    update_preview_cursor(this);
    update();
}

ScopeSurface::ScopeSurface(QQuickItem *parent) : QQuickFramebufferObject(parent) {
    setMirrorVertically(true);
    setAcceptHoverEvents(true);
}

QQuickFramebufferObject::Renderer *ScopeSurface::createRenderer() const {
    return new ScopeRenderer();
}

QVariantList ScopeSurface::menuEntries() const {
    QVariantList entries;
    for (const auto &mode : scope_menu()) {
        entries.append(QVariantMap{
            {QStringLiteral("label"), QString::fromUtf8(mode.label.data(), static_cast<qsizetype>(mode.label.size()))},
            {QStringLiteral("tag"), mode.tag},
            {QStringLiteral("checked"), mode.checked},
        });
    }
    return entries;
}

void ScopeSurface::selectMode(int tag) {
    shrimply_qt_select_scope(tag);
    update();
}

void ScopeSurface::toggleElement(float y) {
    if (shrimply_qt_scope_input(y, height(), true, false)) update();
}

void ScopeSurface::hoverMoveEvent(QHoverEvent *event) {
    if (shrimply_qt_scope_hover(event->position().y(), height(), true)) update();
    QQuickFramebufferObject::hoverMoveEvent(event);
}

void ScopeSurface::hoverLeaveEvent(QHoverEvent *event) {
    if (shrimply_qt_scope_hover(0, height(), false)) update();
    QQuickFramebufferObject::hoverLeaveEvent(event);
}

void ScopeSurface::wheelEvent(QWheelEvent *event) {
    constexpr float wheel_angle_per_step = 120.0f;
    const bool lines = event->pixelDelta().isNull();
    const float offset = lines ? -event->angleDelta().y() / wheel_angle_per_step
                               : -event->pixelDelta().y();
    const bool handled = shrimply_qt_scope_input(offset, height(), false, lines);
    event->setAccepted(handled);
    if (handled) update();
}

AudioMeterSurface::AudioMeterSurface(QQuickItem *parent) : QQuickFramebufferObject(parent) {
    setMirrorVertically(true);
}

QQuickFramebufferObject::Renderer *AudioMeterSurface::createRenderer() const {
    return new AudioMeterRenderer();
}

} // namespace shrimply
