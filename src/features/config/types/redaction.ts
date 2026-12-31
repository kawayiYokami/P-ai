export type CustomRule = {
  enabled: boolean;
  kind: "literal" | "regex";
  pattern: string;
  label?: string;
};

export type RedactionConfig = {
  builtins: string[];
  custom: CustomRule[];
};

// 示意只使用固定的虚构后缀，不接收匹配内容。
export function redactionExample(label?: string): string | null {
  const name = label?.trim() || "CUSTOM";
  if (!/^[A-Za-z][A-Za-z0-9_]{0,31}$/.test(name)) return null;
  return `{{${name.toUpperCase()}_57c2af8361da2c1d7ad4def4716a425f}}`;
}

export const redactionGroups = {
  credentials: ["apiKey", "token", "privateKey", "password"],
  personal: ["email", "phone", "idCard", "bankCard"],
  device: ["home", "ip", "mac"],
};

export function copyRedaction(value?: RedactionConfig): RedactionConfig {
  return {
    builtins: [...(value?.builtins ?? [])].sort(),
    custom: (value?.custom ?? []).map(({ enabled, kind, pattern, label }) => ({
      enabled, kind, pattern, label: label?.trim() ?? "",
    })),
  };
}
