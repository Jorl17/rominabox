import { ArrowLeft } from "lucide-react";
import "./BackHeading.css";

export function BackHeading({
  children,
  label,
  onBack,
}: {
  children: string;
  label: string;
  onBack: () => void;
}) {
  return (
    <button
      type="button"
      className="panel-back"
      onClick={onBack}
      aria-label={label}
    >
      <ArrowLeft size={21} />
      {children}
    </button>
  );
}
