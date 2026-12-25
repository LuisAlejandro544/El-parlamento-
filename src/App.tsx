/**
 * @license
 * SPDX-License-Identifier: Apache-2.0
 */

/**
 * Propósito y lógica:
 * - Vista web mínima solicitada explícitamente ("solo Hello World") para permitir
 *   la compilación y trabajo del proyecto móvil en Godot 4.8 + Rust 1.101 + Lua 5.5.1.
 */
export default function App() {
  return (
    <main className="flex min-h-screen items-center justify-center bg-[#F4F2EC] text-[#1F3448]">
      <h1 className="text-4xl font-semibold tracking-tight">Hello World</h1>
    </main>
  );
}
