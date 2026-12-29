/* A Windows game made into one program contains the rest of the game packed
 * after the launcher (written in packaging/windows_pack.rs). Here we find the
 * pack, unpack it once into the game's own folder under the per-user
 * application data, and check that folder at every launch. */
#ifndef ROMINABOX_UNPACK_H
#define ROMINABOX_UNPACK_H

#include <stddef.h>
#include <stdint.h>
#include <wchar.h>

/* Join a UTF-8 relative name to a Windows folder. Free the result after use. */
wchar_t *unpack_join(const wchar_t *folder, const char *relative);
int unpack_matches(const wchar_t *path, uint64_t size, int whole, const unsigned char expected[32]);
typedef int (*UnpackProgress)(uint64_t done, uint64_t total);
int unpack_verify(const wchar_t *path, uint64_t size, int whole, const unsigned char expected[32],
                  UnpackProgress progress, uint64_t completed, uint64_t total);

/* When `self`, this program, contains its game, make sure the game is
 * unpacked under `local_app_data`, with the unpacking dialog shown during
 * unpacking, return the folder (UTF-8) and the launcher in it, and return 1.
 * We show the dialog only when `shown`, so a quiet launch has none. Return 0
 * when this program contains no game, because it is part of a game laid out
 * as a folder, or the launcher that we already unpacked. */
int unpack_game(const wchar_t *self, const char *local_app_data, int shown, char *folder, size_t folder_cap,
                wchar_t *program, size_t program_cap);

/* Remove `path` and everything in it. We remove a link or junction itself,
 * and never follow it. */
void unpack_remove_tree(const wchar_t *path);

/* Remove every unpacked version of the game unpacked in `folder` (UTF-8),
 * that one included. */
void unpack_forget_all(const char *folder);

#endif
