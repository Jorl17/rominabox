#ifndef ROMINABOX_LAUNCH_RESOURCES_H
#define ROMINABOX_LAUNCH_RESOURCES_H
#include "launch.h"

/* In the process responsible for the lifetime of the game. Begin before
 * installation, attach after resolving content and finish before making
 * the game portable or uninstalling it. */
int launch_resources_begin(const LaunchGame *game, const char *user_data);
void launch_resources_attach(const LaunchGame *game, const char *resources, const char *content);
/* Keep the lock across a transfer after the player has stopped. */
void launch_resources_detach(void);
void launch_resources_finish(void);
/* Resolve the view inside the player, where the system path is known. */
void launch_resources_view(const char *directory, const char *data, const LaunchPlaces *places,
                           char *path, char *source);
#endif
