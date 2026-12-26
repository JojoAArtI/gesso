# The Community tab

The Community tab in Gesso shows [`registry.json`](registry.json). To add your UI:

1. Put its source on GitHub or somewhere else public.
2. Run `cargo run -p gesso-cli -- pack path/to/your-ui`. It checks everything, makes a `.gesso.zip`, and prints an entry.
3. Upload the zip to a release of your repo.
4. Fix the two links in the entry, add it to `registry.json`, and open a pull request.

For an update, do the same and change `version`, `download` and `sha256`. People are asked again if it wants new permissions.

## What reviewers check

- The zip matches the source. If it's built, the source has to say how.
- Each permission is used for something people can see.
- `network` addresses make sense. Be extra careful when they come with `windows:read`, `apps:read` or `system:read`, because the UI could then send that data out.
- No hidden or scrambled code.
- It works in `gesso-ui play`, in light and dark.
- It doesn't pass itself off as another company's product.

Being listed isn't a promise that a UI is safe. Reports of bad ones go through [SECURITY.md](../SECURITY.md) and get them removed from the list.
