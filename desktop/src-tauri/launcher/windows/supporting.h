#ifndef RIB_SUPPORTING_H
#define RIB_SUPPORTING_H

#include <wchar.h>

/* Resolve before starting the sandboxed process. A null result means that the
 * game files are in the executable. */
const char *support_prepare(const wchar_t *program, const char *resources,
                            const char *local, const char *identity);
int support_can_grant(const wchar_t *folder);
void support_portable(void);
void support_uninstall(void);

#endif
