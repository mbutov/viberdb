# viberdb

Read the history of Viber Desktop on your own computer: chats, messages, search, export to HTML pages,
a backup copy, and an MCP server for agents. Read only and offline: viberdb never changes the
Viber profile and uses the network only to check for a new version.

    npx viberdb web            # the history in the browser
    npx viberdb chats
    npx viberdb search "invoice"
    npx viberdb mcp            # the MCP server over stdio

This package runs the viberdb binary of your platform (Linux x64, macOS arm64, Windows x64), which npm
installs as an optional dependency. Update: `npx viberdb@latest` or `npm update -g viberdb`.

Documentation: https://mbutov.github.io/viberdb/ (Russian: https://mbutov.github.io/viberdb/ru/).
Source and issues: https://github.com/mbutov/viberdb
