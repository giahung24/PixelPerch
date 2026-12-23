# Security policy

This is about PixelPier. A problem that is in
[PixelPerch](https://github.com/Rover1218/PixelPerch) too, the app it is
built on, is worth reporting there as well.

## Supported versions

Only the latest version of PixelPier gets fixes. Installed copies offer it by
themselves, so please check that a problem is still there in the
[latest release](https://github.com/giahung24/PixelPier/releases/latest).

## Reporting a problem

Please **don't** write about a security problem in public.

Report it privately instead:
[Security → Report a vulnerability](https://github.com/giahung24/PixelPier/security/advisories/new).
Only the maintainer can see it.

Please include:

- what the problem is and what someone could do with it;
- the steps to show it, and the PixelPier and Windows versions;
- how you use PixelPier (installed with the setup, or its exe alone).

PixelPier is one person's project, so an answer may take some days. Once a fix
is out, the report can be made public, with credit to you if you'd like.

## Good to know

- Updates are only installed when they are signed with PixelPier's own key,
  and only when you say so. The key's public half is `res/update-key.txt`.
- The setup itself has no paid certificate, so Windows warns about it. Take it
  only from the releases page above.
- PixelPier needs no administrator. The setup's step for unread counts,
  off unless you choose it, does: it adds the original project's certificate to this PC.
- What PixelPier keeps stays on your PC. What does go online, and when, is in
  [PRIVACY.md](PRIVACY.md).
