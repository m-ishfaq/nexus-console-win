# Nexus Console Installer Exit Codes

This document describes the exit codes returned by the Windows NSIS installer for Nexus Console.

## Supported Exit Codes

| Exit Code | Description                                       |
| --------- | ------------------------------------------------- |
| 0         | Installation completed successfully.              |
| 1         | Installation was cancelled by the user.           |
| 2         | Installation was aborted by the installer script. |

## Troubleshooting

### Exit Code 0

The installation completed successfully.

### Exit Code 1

The installation was cancelled by the user. Run the installer again if you want to proceed.

### Exit Code 2

The installation was aborted by the installer script. Check the installation conditions, available disk space, permissions, and Windows environment before trying again.

If the problem persists, report it through the project's GitHub Issues page:

https://github.com/m-ishfaq/nexus-console-win/issues

## Additional Information

Nexus Console uses the Nullsoft Scriptable Install System (NSIS) installer generated through Tauri.

For general NSIS exit-code information, refer to:

https://nsis.sourceforge.io/Docs/AppendixD.html
