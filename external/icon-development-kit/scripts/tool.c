#include <glib.h>
#include <string.h>

typedef struct
{
  GString *str;
  int indent;
  gboolean preserve_text;
  GString *text;
} ParserData;

static void
indent_for_elt (GString *s,
                int      indent)
{
  g_string_append_printf (s, "\n%*s", indent, " ");
}

static void
indent_for_attr (GString *s,
                 int      indent)
{
  g_string_append_printf (s, "\n%*s", indent + 8, " ");
}

static void
append_attr (ParserData *data,
             const char *name,
             const char *value)
{
  indent_for_attr (data->str, data->indent);
  g_string_append_printf (data->str, "%s='%s'", name, value);
}

static void
check_attrs (const char  *element_name,
             const char **attr_names,
             const char **attr_values,
             ParserData  *data)
{
  gboolean has_stroke = FALSE;
  gboolean has_fill = FALSE;
  const char *names[] = { "transparent", "foreground", "error", "success", "warning", "accent" };
  char *fill = NULL;
  char *stroke = NULL;

  for (unsigned int i = 0; attr_names[i]; i++)
    {
      if (strcmp (attr_names[i], "class") == 0)
        {
          GStrv strv = g_strsplit_set (attr_values[i], " ", 0);

          for (unsigned int j = 0; strv[j]; j++)
            {
              if (g_str_has_suffix (strv[j], "-fill"))
                fill = g_strndup (strv[j], strlen (strv[j]) - strlen ("-fill"));
              else if (g_str_has_suffix (strv[j], "-stroke"))
                stroke = g_strndup (strv[j], strlen (strv[j]) - strlen ("-stroke"));
            }

          g_strfreev (strv);
        }

      if (strcmp (attr_names[i], "gpa:stroke") == 0)
        has_stroke = TRUE;
      if (strcmp (attr_names[i], "gpa:fill") == 0)
        has_fill = TRUE;
    }

  if (fill && strcmp (fill, "transparent") != 0 && !has_fill)
    append_attr (data, "gpa:fill", fill);

  if (stroke && strcmp (stroke, "transparent") != 0 && !has_stroke)
    append_attr (data, "gpa:stroke", stroke);

  g_free (fill);
  g_free (stroke);
}

static void
start_element_cb (GMarkupParseContext  *context,
                  const char           *element_name,
                  const char          **attr_names,
                  const char          **attr_values,
                  gpointer              user_data,
                  GError              **gmarkup_error)
{
  ParserData *data = user_data;

  data->indent += 2;

  indent_for_elt (data->str, data->indent);
  g_string_append (data->str, "<");
  g_string_append (data->str, element_name);

  for (unsigned int i = 0; attr_names[i]; i++)
    append_attr (data, attr_names[i], attr_values[i]);

  check_attrs (element_name, attr_names, attr_values, data);

  g_string_append (data->str, ">");

  data->preserve_text = strcmp (element_name, "style") == 0;
  g_string_set_size (data->text, 0);
}

static void
end_element_cb (GMarkupParseContext *context,
                const gchar         *element_name,
                gpointer             user_data,
                GError             **error)
{
  ParserData *data = user_data;

  if (data->preserve_text)
    g_string_append (data->str, data->text->str);
  else
    indent_for_elt (data->str, data->indent);
  g_string_append (data->str, "</");
  g_string_append (data->str, element_name);
  g_string_append (data->str, ">");

  data->indent -= 2;
}

static void
text_cb (GMarkupParseContext  *context,
         const char           *text,
         size_t                len,
         gpointer              user_data,
         GError              **error)
{
  ParserData *data = user_data;

  if (data->preserve_text)
    g_string_append_len (data->text, text, len);
}

static gboolean
convert_file (const char  *file,
              GError     **error)
{
  GMarkupParseContext *context;
  GMarkupParser parser = {
    start_element_cb,
    end_element_cb,
    text_cb,
    NULL, NULL,
  };
  char *text;
  size_t len;
  ParserData data;

  if (!g_file_get_contents (file, &text, &len, error))
    return FALSE;

  data.str = g_string_new ("");
  data.indent = 0;
  data.preserve_text = FALSE;
  data.text = g_string_new ("");

  context = g_markup_parse_context_new (&parser, G_MARKUP_PREFIX_ERROR_POSITION, &data, NULL);
  if (!g_markup_parse_context_parse (context, text, len, error))
    return FALSE;

  if (!g_file_set_contents (file, data.str->str, data.str->len, error))
    return FALSE;

  g_string_free (data.str, TRUE);
  g_string_free (data.text, TRUE);

  return TRUE;
}

int
main (int argc, char *argv[])
{
  GError *error = NULL;

  for (unsigned int i = 1; i < argc; i++)
    {
      if (!convert_file (argv[i], &error))
        return 1;
    }

  return 0;
}
