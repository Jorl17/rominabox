/* Exercise the Windows driver without acquiring a keyboard or a window.
 * DirectInput can sample the keys before the window dispatches Alt+Enter. */
#include "input/drivers/dinput.c"

static BYTE keys[256];
static settings_t settings;
static retro_keybind_set bindings[1];
static int failures;
enum retro_key rarch_keysym_lut[RETROK_LAST];
uint8_t g_win32_flags;

settings_t *config_get_ptr(void) { return &settings; }
uintptr_t video_driver_window_get(void) { abort(); }
uint16_t win32_get_keyboard_mods(void) { abort(); }
void input_keyboard_event(bool down, unsigned code, uint32_t character,
      uint16_t mod, unsigned device) { abort(); }

static HRESULT WINAPI read_keys(LPDIRECTINPUTDEVICE8 device, DWORD bytes, LPVOID value)
{
   if (bytes != sizeof(keys))
      abort();
   memcpy(value, keys, bytes);
   return DI_OK;
}

static IDirectInputDevice8AVtbl table = {.GetDeviceState = read_keys};
static IDirectInputDevice8A keyboard = {&table};
static struct dinput_input driver = {.keyboard = &keyboard};

static void expect_start(const char *phase, int expected)
{
   int start;
   dinput_poll(&driver);
   start = dinput_input_state(&driver, NULL, NULL, NULL, bindings, false,
         0, RETRO_DEVICE_JOYPAD, 0, RETRO_DEVICE_ID_JOYPAD_START);
   if (start != expected)
   {
      fprintf(stderr, "FAIL %s: Start=%d, expected %d\n", phase, start, expected);
      failures++;
   }
}

static void check_chord(unsigned alt, unsigned enter, enum retro_key key)
{
   alt_enter_reset();
   rarch_keysym_lut[key] = (enum retro_key)enter;
   bindings[0][RETRO_DEVICE_ID_JOYPAD_START].attr = RETRO_KEYBIND_PACK(0, key, true);
   keys[alt] = keys[enter] = 0x80;
   expect_start("before window event", 0);
   if (alt_enter_fullscreen_due())
      abort();
   alt_enter_note(key, true, RETROKMOD_ALT);
   if (!alt_enter_fullscreen_due())
      abort();
   expect_start("after window event", 0);
   keys[alt] = 0;
   alt_enter_note(key, true, 0);
   expect_start("Alt released, Enter repeating", 0);
   keys[enter] = 0;
   alt_enter_note(key, false, 0);
   expect_start("both released", 0);
   keys[enter] = 0x80;
   alt_enter_note(key, true, 0);
   expect_start("Enter alone", 1);
   keys[enter] = 0;
   alt_enter_note(key, false, 0);
}

int main(void)
{
   check_chord(DIK_LMENU, DIK_RETURN, RETROK_RETURN);
   check_chord(DIK_RMENU, DIK_NUMPADENTER, RETROK_KP_ENTER);
   if (failures)
      return 1;
   puts("DirectInput fullscreen and Start checks passed");
   return 0;
}
