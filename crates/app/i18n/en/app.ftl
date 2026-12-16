# Bubble for Todoist, English catalog. Every message here exists in fr/app.ftl too.

## Window controls

close = Close
quit = Quit

## First-run window (docs/specs.md, section 4.11)

sign-in-heading = Connect to Todoist
sign-in-intro = Bubble for Todoist needs your personal API token. Copy it from Todoist: Settings, Integrations, Developer.
sign-in-link = Open Todoist integrations settings
sign-in-token-rejected = Todoist no longer accepts the saved token. Enter a new one.
sign-in-token-label = API token
sign-in-show = Show
sign-in-hide = Hide
sign-in-connect = Connect
sign-in-checking = Checking…
sign-in-refused = Todoist refused this token. Check that you copied all of it.
sign-in-unreachable = Cannot reach Todoist. Check your connection and try again.
# $error: the error, in English.
sign-in-failed = Sign-in failed: { $error }

## Error windows

error-keyring-heading = System keyring unavailable
error-keyring-windows = Bubble for Todoist keeps your Todoist token in Windows Credential Manager, which returned an error.
error-keyring-linux = Bubble for Todoist keeps your Todoist token in the system keyring, through the Secret Service. Start and unlock a Secret Service provider, such as GNOME Keyring or KWallet, then start Bubble for Todoist again.
error-settings-heading = Cannot read the settings
# $path: the settings file.
error-settings-text = Fix or delete { $path }, then start Bubble for Todoist again.
error-start-heading = Bubble for Todoist cannot start
error-engine-stopped = The sync engine stopped.
