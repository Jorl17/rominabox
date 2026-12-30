import { Check, LoaderCircle, TriangleAlert } from "lucide-react";
import React, { useRef } from "react";
import * as bridge from "./bridge";
import { Help } from "./Help";

export function FirmwareStatus({
  systemName,
  blocked,
  assessment,
}: {
  systemName: string;
  blocked: boolean;
  assessment: bridge.FirmwareAssessment | null;
}) {
  const recommended = assessment?.notices.some(
    (notice) => notice.kind === bridge.FirmwareNoticeKind.Recommended,
  );
  if (!blocked && !recommended) {
    return (
      <span className="ready">
        <Check size={17} />
        Ready to go
      </span>
    );
  }
  if (!assessment) {
    return (
      <span className="waiting" role="status">
        <LoaderCircle size={17} className="spin" />
        Checking what {systemName} needs
      </span>
    );
  }
  const required = assessment.notices.some(
    (notice) => notice.kind === bridge.FirmwareNoticeKind.Required,
  );
  return (
    <span className="waiting" role="status">
      <TriangleAlert size={17} />
      {recommended && !blocked
        ? `${systemName} BIOS file is recommended`
        : required
          ? `${systemName} needs a BIOS file`
          : "Check the BIOS files"}
    </span>
  );
}

/**
 * The BIOS files we bundle with a game. For a console whose BIOS is optional,
 * the button is labelled Optional, and we describe the BIOS in its help.
 */
export function FirmwarePicker({
  files,
  onChange,
  blocked,
  assessment,
  onError,
}: {
  files: string[];
  onChange: React.Dispatch<React.SetStateAction<string[]>>;
  blocked: boolean;
  assessment: bridge.FirmwareAssessment | null;
  onError: (reason: unknown) => void;
}) {
  // We describe an optional BIOS in the help of the button, not on the page.
  const { Unmatched, Optional, Incompatible } = bridge.FirmwareNoticeKind;
  const firmwareNotices = (assessment?.notices ?? []).filter(
    (notice) =>
      notice.kind !== Unmatched &&
      notice.kind !== Optional &&
      notice.kind !== Incompatible,
  );
  const optionalHelp = assessment?.notices.find(
    (notice) => notice.kind === Optional,
  )?.text;
  const firmwareStops = assessment?.canContinue === false;
  const input = useRef<HTMLInputElement>(null);
  return (
    <div className={firmwareStops ? "firmware-required" : "firmware-optional"}>
      {firmwareNotices.map((notice) => (
        <p
          className="firmware-status"
          key={notice.kind + notice.text}
          role={
            notice.kind === bridge.FirmwareNoticeKind.Required
              ? "alert"
              : "status"
          }
        >
          {notice.text}
        </p>
      ))}
      <div className="firmware-picker">
        <button
          type="button"
          className="secondary"
          onClick={async () => {
            if (!bridge.native) {
              input.current?.click();
              return;
            }
            try {
              const paths = await bridge.pickFirmware();
              onChange((current) => [...new Set([...current, ...paths])]);
            } catch (e) {
              onError(e);
            }
          }}
        >
          {blocked && files.length === 0
            ? "Choose BIOS files"
            : `Add BIOS files${optionalHelp ? " (optional)" : ""}`}
        </button>
        <input
          ref={input}
          type="file"
          hidden
          multiple
          data-firmware
          onChange={(e) => {
            const names = [...(e.target.files ?? [])].map((file) => file.name);
            onChange((current) => [...new Set([...current, ...names])]);
            e.target.value = "";
          }}
        />
        <Help>{optionalHelp ?? "Choose the BIOS files for this console."}</Help>
        {files.map((path) => {
          const name = path.split(/[\\/]/).pop() || path;
          const reported = assessment?.files.find((file) => file.name === name);
          return (
            <div className="firmware-file" key={path}>
              <span>{name}</span>
              <button
                type="button"
                className="text-button"
                aria-label={"Remove " + name}
                onClick={() =>
                  onChange((current) => current.filter((file) => file !== path))
                }
              >
                Remove
              </button>
              {reported?.reason && (
                <p className="firmware-reason">{reported.reason}</p>
              )}
            </div>
          );
        })}
      </div>
    </div>
  );
}
