export const SECRET_NAME_RE = /^[A-Za-z_][A-Za-z0-9_]*$/;
export const ATTRIBUTE_KEY_RE = /^[\p{L}\p{N}_.-]{1,48}$/u;

export function validateSecretName(raw: string): string | null {
  const trimmed = raw.trim();
  if (!trimmed) {
    return "请输入名称。";
  }
  if (!SECRET_NAME_RE.test(trimmed)) {
    return `名称 '${trimmed}' 格式无效：仅支持英文字母、数字和下划线，且必须以字母或下划线开头。`;
  }
  return null;
}

export function formatError(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

export function stripBom(text: string): string {
  return text.startsWith("\uFEFF") ? text.slice(1) : text;
}
