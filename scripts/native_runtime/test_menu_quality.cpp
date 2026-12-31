/* Exercise the staged menu with a core and an editor at the host boundary. */
#include "test_menu_orchestration.hpp"
#include "test_arguments.h"
#include "test_environment.h"

int main(int argc, char **argv)
{
   Utf8Arguments utf8(argc, argv);
   if (utf8.argc() != 3) return 2;
   argv = utf8.argv();
   test_setenv("ROMINABOX_RML_ASSETS", argv[1]);
   test_setenv("ROMINABOX_DATA_DIR", argv[2]);
   test_unsetenv("ROMINABOX_MENU_SCRIPT");
   std::string folder = std::string(argv[2]) + "/";
   const auto request = folder + "edit.ribsettings";
   const auto reply = folder + "edit-reply.cfg";
   const auto marker = folder + "edit-active";
   auto& scale = host.options["pcsx2_upscale_multiplier"];
   auto& filter = host.options["pcsx2_anisotropic_filtering"];
   scale = "1";
   filter = "0";
   void *menu = fixes::open_menu();
   if (!menu) return 1;
   click_and_frame(menu, "options");
   click_and_frame(menu, "video");
   if (view.document.has_element("game-settings"))
   {
      check(!view.document.has_element("quality-panel"), "no presets for a core without a ladder");
      auto *button = view.document.root()->GetElementById("game-settings");
      auto *label = button->GetFirstChild();
      check(label && label->GetBox().GetSize().x > 0 && label->GetBox().GetSize().y > 0,
            "the Game settings label has a visible layout box");
      host.editor_available = true;
      click_and_frame(menu, "game-settings");
      auto text = read_file(std::filesystem::u8path(request));
      check(text.size() == 35 && inspect.has_class("body", "editing-settings"),
            "Game settings opens the same editor");
      if (text.size() == 35)
      {
         std::string answer = "session = \"" + text.substr(2, 32)
               + "\"\ngenesis_plus_gx_region_detect = \"ntsc-u\"\n";
         filestream_write_file(reply.c_str(), answer.c_str(), answer.size());
         host.clock_us += 250000;
         frame(menu);
         check(host.options["genesis_plus_gx_region_detect"] == "ntsc-u"
               && !inspect.has_class("body", "editing-settings"), "apply and return to Video");
      }
      rib_menu_destroy(menu);
      return failures ? 1 : 0;
   }
   const auto ini = std::filesystem::u8path(folder) / "config/ROM-in-a-Box/ini.cfg";
   std::filesystem::create_directories(ini.parent_path());
   const std::string shipped = "EmuCore/EnableGameFixes = \"true\"\n";
   filestream_write_file(ini.u8string().c_str(), shipped.data(), shipped.size());
   check(inspect.text("quality-state") == "ORIGINAL", "video shows the current preset");
   click_and_frame(menu, "quality");
   click_and_frame(menu, "quality-4");
   check(scale == "6" && filter == "16", "Ultra changes the core options together");
   host.editor_available = true;
   auto visible = [](const char *id) {
      int x, y, w, h;
      return inspect.box(id, &x, &y, &w, &h) && x >= 0 && y >= 0 && x + w <= 960 && y + h <= 600;
   };
   check(visible("quality-reset") && visible("quality-edit") && visible("quality-back"),
         "all quality actions fit in the game window");
   check(!visible("quality-next"), "all presets and Custom fit on one page");
   click_and_frame(menu, "quality-edit");
   host.clock_us += 31000000;
   frame(menu);
   check(!inspect.has_class("body", "editing-settings") && scale == "6",
         "a failed start cannot leave the game blocked");
   click_and_frame(menu, "quality-edit");
   const auto installing = folder + "edit-installing";
   filestream_write_file(installing.c_str(), "", 0);
   host.editor_active = true;
   host.clock_us += 61000000;
   frame(menu);
   check(inspect.has_class("body", "editing-settings"), "a long install keeps the menu paused");
   host.editor_active = false;
   host.clock_us += 31000000;
   frame(menu);
   check(!inspect.has_class("body", "editing-settings") && !std::filesystem::exists(installing),
         "a crashed installer releases the menu and retires its marker");
   for (std::string outcome : {"crash", "stale", "cancel", "closed", "apply"})
   {
      click_and_frame(menu, "quality-edit");
      auto text = read_file(std::filesystem::u8path(request));
      check(text.size() == 35 && text.substr(0, 2) == "1\n", "open a settings request");
      if (text.size() != 35) break;
      host.editor_active = true;
      filestream_write_file(marker.c_str(), "", 0);
      host.waits_in_background = true;
      host.clock_us += 250000;
      frame(menu);
      check(visible("editing-title") && !visible("background-pause-title"),
            "show why the menu is paused instead of the background message");
      if (outcome == "closed")
      {
         // The same graphics context lifecycle as a transition to fullscreen.
         rib_menu_context_destroy(menu);
         rib_menu_context_reset(menu);
         frame(menu);
         check(visible("editing-title"), "the pause card survives a graphics context reset");
      }
      hover_and_frame(menu, "quality-0");
      host.pointer.pressed = true;
      frame(menu);
      host.pointer.pressed = false;
      frame(menu);
      rib_menu_key(menu, RIB_KEY_CANCEL);
      rib_menu_key(menu, RIB_KEY_RESUME);
      rib_menu_key(menu, RIB_KEY_TOGGLE);
      check(!host.resumes && !host.fullscreen_toggles && !host.quit && rib_menu_consume_toggle(menu)
               && inspect.has_class("body", "editing-settings"),
            "keep the game paused and ignore input while editing");
      if (outcome != "crash")
      {
         std::string answer = "session = \"" + text.substr(2, 32) + "\"\n";
         if (outcome == "stale")
            answer = "session = \"old\"\npcsx2_upscale_multiplier = \"1\"\n";
         if (outcome == "apply")
            answer += "pcsx2_upscale_multiplier = \"3\"\nunrelated = \"bad\"\nEmuCore/EnableGameFixes = \"false\"\n";
         filestream_write_file(reply.c_str(), answer.data(), answer.size());
      }
      host.clock_us += 250000;
      frame(menu);
      check(scale == "6", "the game waits until the window closes");
      host.editor_active = host.waits_in_background = false;
      host.clock_us += 250000;
      frame(menu);
      frame(menu);
      check(!inspect.has_class("body", "editing-settings") && visible("quality-edit"),
            "return to Quality on window close or crash");
      check(scale == (outcome == "apply" ? "3" : "6") && !host.options.count("unrelated"),
            "only apply confirmed settings declared by the core");
      check(read_file(std::filesystem::u8path(request)).empty(), "retire the request");
   }
   check(read_file(ini) == "EmuCore/EnableGameFixes = \"false\"\n", "save restart-only choices");
   click_and_frame(menu, "quality-0");
   click_and_frame(menu, "quality-custom");
   check(scale == "3" && filter == "16", "the player can return to Custom");
   click_and_frame(menu, "quality-reset");
   click_and_frame(menu, "quality-reset");
   check(scale == "1" && filter == "0", "restore the packaged quality");
   rib_menu_destroy(menu);
   return failures ? 1 : 0;
}
