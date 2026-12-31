import { invoke } from "@tauri-apps/api/core";
import { useEffect, useMemo, useState } from "react";
import { LoaderCircle } from "lucide-react";
import { BackHeading } from "./BackHeading";
import { GameOptions, useGameOptions } from "./GameOptions";
import { VisualOptions } from "./MenuCards";
import { SettingsImport } from "./SettingsImport";
import * as bridge from "./bridge";

type Props = { game: bridge.InstalledGame; back: () => void };

export function InstalledSettings({ game, back }: Props) {
  const [document, setDocument] = useState<bridge.PlayerSettings | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    bridge.gameSettings(game.identity).then(
      (result) => {
        if (current) setDocument(result);
      },
      (reason) => {
        if (current) setError(String(reason));
      },
    );
    return () => {
      current = false;
    };
  }, [game.identity]);
  return (
    <section
      className="game-data installed-settings"
      aria-label="Game settings"
    >
      <div className="heading-row">
        <h1>
          <BackHeading label="Back to installed games" onBack={back}>
            Game settings
          </BackHeading>
        </h1>
        <strong>{game.title}</strong>
      </div>
      {error ? (
        <p role="alert">{error}</p>
      ) : document ? (
        <Editor game={game} back={back} initial={document} />
      ) : (
        <LoaderCircle
          className="spinner"
          role="status"
          aria-label="Reading settings"
        />
      )}
    </section>
  );
}

type Session = { game: bridge.InstalledGame; settings: bridge.PlayerSettings };

export function RunningSettings() {
  const [session, setSession] = useState<Session | null>(null);
  const [error, setError] = useState("");
  useEffect(() => {
    let current = true;
    invoke<Session>("editor_document").then(
      (doc) => {
        if (current) setSession(doc);
      },
      (reason) => {
        if (current) setError(String(reason));
      },
    );
    return () => {
      current = false;
    };
  }, []);
  return (
    <div className="app-shell">
      <header className="app-header">
        <div className="wordmark">ROM-in-a-Box</div>
      </header>
      <section
        className="game-data installed-settings"
        aria-label="Game settings"
      >
        {error ? (
          <p role="alert">{error}</p>
        ) : session ? (
          <>
            <div className="heading-row">
              <h1>Game settings</h1>
              <strong>{session.game.title}</strong>
            </div>
            <Editor
              game={session.game}
              initial={session.settings}
              live
              back={() =>
                void invoke("editor_reply", { choices: null }).catch((reason) =>
                  setError(String(reason)),
                )
              }
            />
          </>
        ) : (
          <LoaderCircle
            className="spinner"
            role="status"
            aria-label="Reading settings"
          />
        )}
      </section>
    </div>
  );
}

function Editor({
  game,
  back,
  initial,
  live = false,
}: Props & { initial: bridge.PlayerSettings; live?: boolean }) {
  const [draft, setDraft] = useState<bridge.Enhancements>({
    choices: initial.choices,
  });
  const [error, setError] = useState("");
  const [saving, setSaving] = useState(false);
  const [reset, setReset] = useState(0);
  const available = useMemo(
    () => ({
      ...initial.options,
      textures: null,
      intelMacsAvailable: false,
    }),
    [initial],
  );
  const options = useGameOptions(
    game.system,
    initial.target,
    false,
    false,
    "",
    draft,
    setDraft,
    (reason) => setError(String(reason)),
    available,
  );
  async function apply() {
    setSaving(true);
    try {
      if (live) {
        await invoke("editor_reply", { choices: draft.choices });
        return;
      }
      await bridge.saveGameSettings(
        game.identity,
        initial.revision,
        draft.choices,
      );
      back();
    } catch (reason) {
      setError(String(reason));
      setSaving(false);
    }
  }
  return (
    <>
      <fieldset disabled={saving}>
        <SettingsImport options={options} />
        <VisualOptions key={reset} options={options}>
          {null}
        </VisualOptions>
        <GameOptions options={options} />
      </fieldset>
      {error && <p role="alert">{error}</p>}
      <div className="game-data-actions">
        <button
          type="button"
          className="text-button"
          disabled={saving}
          onClick={() => {
            setDraft({ choices: initial.defaults });
            setReset(reset + 1);
            setError("");
          }}
        >
          Restore defaults
        </button>
        <button
          type="button"
          className="secondary"
          disabled={saving}
          onClick={back}
        >
          Cancel
        </button>
        <button
          type="button"
          className="primary"
          disabled={saving}
          onClick={apply}
        >
          {saving ? "Saving…" : "Apply"}
        </button>
      </div>
    </>
  );
}
