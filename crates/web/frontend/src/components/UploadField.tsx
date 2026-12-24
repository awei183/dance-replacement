import { Upload } from "lucide-react";
import { useEffect, useRef } from "react";

type UploadFieldProps = {
  label: string;
  hint: string;
  accept: string;
  accent?: boolean;
  file: File | null;
  onChange: (file: File | null) => void;
};

export function UploadField({ label, hint, accept, accent, file, onChange }: UploadFieldProps) {
  const inputRef = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (!file && inputRef.current) inputRef.current.value = "";
  }, [file]);
  return (
    <label
      className={`upload-field ${accent ? "upload-field-accent" : ""}`}
    >
      <input
        ref={inputRef}
        type="file"
        accept={accept}
        onChange={(event) => onChange(event.target.files?.[0] ?? null)}
      />
      <span className="upload-icon"><Upload size={17} strokeWidth={1.8} /></span>
      <span className="upload-label">{label}</span>
      <span className="upload-hint">{hint}</span>
      <span className={`upload-file ${file ? "upload-file-selected" : ""}`}>
        {file?.name ?? "点击选择文件"}
      </span>
    </label>
  );
}
