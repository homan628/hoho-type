// Observe GTK's committed text, marked text and Enter separately.
#include <gtk/gtk.h>

static char *preedit;
static unsigned int activations;

static void observe(GtkEntry *entry, gpointer unused) {
    (void)unused;
    const char *label = gtk_entry_get_visibility(entry) ? "" : "password ";
    char *state = g_strdup_printf("%s%u|%s|%s", label, activations,
                                 gtk_entry_get_text(entry), preedit);
    if (!g_file_set_contents("state", state, -1, NULL))
        g_error("Failed to write GTK test state");
    g_free(state);
}

static void marked(GtkEntry *entry, const char *text, gpointer unused) {
    g_free(preedit);
    preedit = g_strdup(text);
    observe(entry, unused);
}

static void activate(GtkEntry *entry, gpointer unused) {
    ++activations;
    observe(entry, unused);
}

static GtkWidget *input_field(GtkWidget *box) {
    GtkWidget *field = gtk_entry_new();
    gtk_container_add(GTK_CONTAINER(box), field);
    g_signal_connect(field, "changed", G_CALLBACK(observe), NULL);
    g_signal_connect(field, "preedit-changed", G_CALLBACK(marked), NULL);
    g_signal_connect(field, "activate", G_CALLBACK(activate), NULL);
    return field;
}

int main(int argc, char **argv) {
    gtk_init(&argc, &argv);
    preedit = g_strdup("");
    GtkWidget *window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
    gtk_window_set_title(GTK_WINDOW(window), "HoHo GTK smoke");
    GtkWidget *box = gtk_box_new(GTK_ORIENTATION_VERTICAL, 0);
    gtk_container_add(GTK_CONTAINER(window), box);
    GtkWidget *field = input_field(box);
    GtkEntry *password = GTK_ENTRY(input_field(box));
    gtk_entry_set_visibility(password, FALSE);
    gtk_entry_set_input_purpose(password, GTK_INPUT_PURPOSE_PASSWORD);
    gtk_widget_show_all(window);
    gtk_widget_grab_focus(field);
    gtk_main();
    return 0;
}
