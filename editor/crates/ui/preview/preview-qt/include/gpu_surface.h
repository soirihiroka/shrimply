#pragma once

#include "shrimply-preview-qt/src/timeline_bridge.cxx.h"

#include <QQuickFramebufferObject>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QImage>
#include <QString>
#include <cstdint>
#include <QUrl>
#include <QVariantList>

namespace shrimply {

void force_opengl();
QString fixed_font_family();
void register_gpu_surfaces();

class TimelineSurface : public QQuickFramebufferObject {
    Q_OBJECT
    Q_PROPERTY(qreal toolsProgress READ toolsProgress NOTIFY timelineLayoutChanged)
    Q_PROPERTY(qreal audioMonitorProgress READ audioMonitorProgress NOTIFY timelineLayoutChanged)
    Q_PROPERTY(QVariantList contextMenuItems READ contextMenuItems NOTIFY contextMenuItemsChanged)
    Q_PROPERTY(QVariantList trackAddMenuItems READ trackAddMenuItems NOTIFY trackAddMenuItemsChanged)

public:
    explicit TimelineSurface(QQuickItem *parent = nullptr);
    Renderer *createRenderer() const override;
    qreal toolsProgress() const { return tools_progress_; }
    qreal audioMonitorProgress() const { return audio_monitor_progress_; }
    void setTimelineLayoutProgress(qreal tools, qreal monitor);
    QVariantList contextMenuItems() const;
    QVariantList trackAddMenuItems() const;
    Q_INVOKABLE void activateContextMenuItem(int index);
    Q_INVOKABLE void activateTrackAddMenuItem(int index);
    Q_INVOKABLE void importTrackFile(const QUrl &url);
    Q_INVOKABLE void confirmTrackRemux(bool remux);
    Q_INVOKABLE void confirmSourceDeletion(bool remove);
    Q_INVOKABLE void setContextMenuControl(int index, qreal value);
    Q_INVOKABLE void finishClipSpeedDialog(bool apply, qreal percentage);
    Q_INVOKABLE void saveContextFrame(const QUrl &url);
    Q_INVOKABLE void deleteContextFoldedTrack();

signals:
    void timelineLayoutChanged();
    void contextMenuItemsChanged();
    void contextMenuRequested(qreal x, qreal y, bool bottomSheet);
    void clipSpeedDialogRequested(const QString &title, qreal percentage, qreal minimum,
                                  qreal maximum, qreal step);
    void trackAddMenuItemsChanged();
    void trackAddMenuRequested(qreal x, qreal y, bool bottomSheet);
    void trackImportRequested();
    void trackRemuxRequested();
    void sourceDeletionRequested(const QString &path);
    void saveFrameRequested();
    void contextActionFailed(const QString &message);
    void deleteTrackRequested(int clipCount);

public slots:
    void presentTrackAddMenu();
    void presentTimelineError();

protected:
    void hoverMoveEvent(QHoverEvent *event) override;
    void hoverLeaveEvent(QHoverEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void mouseUngrabEvent() override;
    void touchEvent(QTouchEvent *event) override;
    void touchUngrabEvent() override;
    void wheelEvent(QWheelEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;
    void dragEnterEvent(QDragEnterEvent *event) override;
    void dragMoveEvent(QDragMoveEvent *event) override;
    void dragLeaveEvent(QDragLeaveEvent *event) override;
    void dropEvent(QDropEvent *event) override;

private:
    void previewDrop(QDropEvent *event, bool entering);
    bool handleFileImportResult(std::uint8_t result);
    void handleActionResult(TimelineActionResult result);
    qreal tools_progress_ = 1.0;
    qreal audio_monitor_progress_ = 1.0;
    bool middle_mouse_grabbed_ = false;
    QPoint middle_cursor_center_;
    QPoint middle_cursor_origin_;
};

class PreviewSurface : public QQuickFramebufferObject {
    Q_OBJECT
    Q_PROPERTY(bool guidesVisible READ guidesVisible WRITE setGuidesVisible NOTIFY guidesVisibleChanged)
    Q_PROPERTY(bool textSelectionAvailable READ textSelectionAvailable NOTIFY textSelectionChanged)
    Q_PROPERTY(bool textSelectionEnabled READ textSelectionEnabled WRITE setTextSelectionEnabled NOTIFY textSelectionChanged)
    Q_PROPERTY(bool recognizingText READ recognizingText NOTIFY textSelectionChanged)
    Q_PROPERTY(bool fullscreenPreview READ fullscreenPreview WRITE setFullscreenPreview NOTIFY fullscreenPreviewChanged)
    Q_PROPERTY(QQuickItem *scopes READ scopes WRITE setScopes)
    Q_PROPERTY(bool penToolActive READ penToolActive NOTIFY paintToolChanged)
    Q_PROPERTY(bool fillToolActive READ fillToolActive NOTIFY paintToolChanged)
    Q_PROPERTY(bool transformToolActive READ transformToolActive NOTIFY paintToolChanged)
    Q_PROPERTY(bool eraserToolActive READ eraserToolActive WRITE setEraserToolActive NOTIFY paintToolChanged)

public:
    explicit PreviewSurface(QQuickItem *parent = nullptr);
    Renderer *createRenderer() const override;
    bool guidesVisible() const;
    bool textSelectionAvailable() const;
    bool textSelectionEnabled() const;
    void setTextSelectionEnabled(bool enabled);
    bool recognizingText() const;
    Q_INVOKABLE bool selectTextContext(float x, float y);
    Q_INVOKABLE bool copySelectedText();
    Q_INVOKABLE void createTextSelection();
    void setGuidesVisible(bool visible);
    bool fullscreenPreview() const;
    void setFullscreenPreview(bool fullscreen);
    QQuickItem *scopes() const { return scopes_; }
    void setScopes(QQuickItem *scopes) { scopes_ = scopes; }
    bool penToolActive() const;
    bool fillToolActive() const;
    bool transformToolActive() const;
    bool eraserToolActive() const;
    void setEraserToolActive(bool active);
    Q_INVOKABLE void selectPenTool();
    Q_INVOKABLE void selectFillTool();
    Q_INVOKABLE void selectTransformTool();
    Q_INVOKABLE void cancelPointerInput();
    Q_INVOKABLE void captureContextImage(bool save);
    Q_INVOKABLE void saveCapturedImage(const QUrl &destination);

signals:
    void guidesVisibleChanged();
    void textSelectionChanged();
    void fullscreenPreviewChanged();
    void paintToolChanged();
    void previewImageSaveRequested();
    void previewImageCaptureFailed(const QString &error);

protected:
    void hoverMoveEvent(QHoverEvent *event) override;
    void hoverLeaveEvent(QHoverEvent *event) override;
    void mousePressEvent(QMouseEvent *event) override;
    void mouseDoubleClickEvent(QMouseEvent *event) override;
    void mouseMoveEvent(QMouseEvent *event) override;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void mouseUngrabEvent() override;
    void wheelEvent(QWheelEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;
    void keyReleaseEvent(QKeyEvent *event) override;
    void focusOutEvent(QFocusEvent *event) override;

private:
    bool fullscreen_preview_ = false;
    QPointer<QQuickItem> scopes_;
    QImage captured_image_;
    std::uint32_t click_count_ = 0;
    std::uint64_t last_click_time_ = 0;
    QPointF last_click_position_;
};

class ScopeSurface : public QQuickFramebufferObject {
    Q_OBJECT

public:
    explicit ScopeSurface(QQuickItem *parent = nullptr);
    Renderer *createRenderer() const override;
    Q_INVOKABLE QVariantList menuEntries() const;
    Q_INVOKABLE void selectMode(int tag);
    Q_INVOKABLE void toggleElement(float y);

protected:
    void hoverMoveEvent(QHoverEvent *event) override;
    void hoverLeaveEvent(QHoverEvent *event) override;
    void wheelEvent(QWheelEvent *event) override;
};

class AudioMeterSurface : public QQuickFramebufferObject {
    Q_OBJECT

public:
    explicit AudioMeterSurface(QQuickItem *parent = nullptr);
    Renderer *createRenderer() const override;
};

} // namespace shrimply
