-- The app's language and the plugin's settings, for the MCP server: it runs without the app. Values are JSON.
CREATE TABLE settings (
  key TEXT PRIMARY KEY,
  value TEXT NOT NULL
) STRICT;
