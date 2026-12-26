#include <gdk/gdkwayland.h>
#include <wayland-client.h>
#include <webkit2/webkit2.h>

typedef struct {
    GtkWidget *view;
    struct wl_callback *pending;
    guint idle;
} FrameSync;

static void cancel_frame(GtkWidget *view G_GNUC_UNUSED, FrameSync *sync) {
    g_clear_pointer(&sync->pending, wl_callback_destroy);
    g_clear_handle_id(&sync->idle, g_source_remove);
}

static void free_sync(gpointer data) {
    FrameSync *sync = data;
    cancel_frame(sync->view, sync);
    g_free(sync);
}

// Drain only damage already submitted by WebKit. A static page schedules no
// more draws, and therefore no more callbacks. Never commit GTK's surface here.
static gboolean paint_pending(gpointer data) {
    FrameSync *sync = data;
    sync->idle = 0;
    if (gtk_widget_get_mapped(sync->view)) {
        GdkWindow *window = gtk_widget_get_window(sync->view);
        G_GNUC_BEGIN_IGNORE_DEPRECATIONS
        gdk_window_process_updates(window, TRUE);
        G_GNUC_END_IGNORE_DEPRECATIONS
    }
    return G_SOURCE_REMOVE;
}

static void frame_ready(void *data, struct wl_callback *callback, uint32_t time G_GNUC_UNUSED) {
    FrameSync *sync = data;
    wl_callback_destroy(callback);
    sync->pending = NULL;
    // EGL may dispatch Wayland events during a buffer swap. Paint after it returns.
    sync->idle = g_idle_add_full(GDK_PRIORITY_REDRAW - 1, paint_pending, sync, NULL);
}

static const struct wl_callback_listener listener = { frame_ready };

static gboolean on_draw(GtkWidget *view, cairo_t *cr G_GNUC_UNUSED, FrameSync *sync) {
    if (sync->pending || sync->idle || !gtk_widget_get_mapped(view))
        return FALSE;

    GdkWindow *window = gdk_window_get_toplevel(gtk_widget_get_window(view));
    GdkMonitor *monitor = gdk_display_get_monitor_at_window(gdk_window_get_display(window), window);
    GdkFrameClock *clock = gtk_widget_get_frame_clock(view);
    if (!monitor || !clock)
        return FALSE;

    // GTK 3 can miss presentation timing on EGL swaps. Assist only when its
    // clock is slower than the current output, allowing for rounding (1%).
    gint64 interval;
    gdk_frame_clock_get_refresh_info(clock, g_get_monotonic_time(), &interval, NULL);
    gint64 rate_mhz = gdk_monitor_get_refresh_rate(monitor);
    if (rate_mhz <= 0 || interval <= 1.01 * G_USEC_PER_SEC * 1000 / rate_mhz)
        return FALSE;

    struct wl_surface *surface = gdk_wayland_window_get_wl_surface(window);
    if (surface) {
        sync->pending = wl_surface_frame(surface);
        if (sync->pending)
            wl_callback_add_listener(sync->pending, &listener, sync);
    }
    return FALSE;
}

void lingrid_sync_webview(WebKitWebView *view) {
#if WEBKIT_CHECK_VERSION(2, 42, 0)
    // Let WebKit use the full display rate when the driver exposes it.
    g_autoptr(WebKitFeatureList) features = webkit_settings_get_all_features();
    for (gsize i = 0; i < webkit_feature_list_get_length(features); i++) {
        WebKitFeature *feature = webkit_feature_list_get(features, i);
        if (g_str_equal(webkit_feature_get_identifier(feature), "PreferPageRenderingUpdatesNear60FPS")) {
            webkit_settings_set_feature_enabled(webkit_web_view_get_settings(view), feature, FALSE);
            break;
        }
    }
#endif
    if (!GDK_IS_WAYLAND_DISPLAY(gtk_widget_get_display(GTK_WIDGET(view))))
        return;

    FrameSync *sync = g_new0(FrameSync, 1);
    sync->view = GTK_WIDGET(view);
    g_object_set_data_full(G_OBJECT(view), "lingrid-frame-sync", sync, free_sync);
    g_signal_connect(view, "unmap", G_CALLBACK(cancel_frame), sync);
    g_signal_connect(view, "draw", G_CALLBACK(on_draw), sync);
}
