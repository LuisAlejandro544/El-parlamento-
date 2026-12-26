#ifndef CRASH_GUARD_H
#define CRASH_GUARD_H

/*
 * Protector contra fallos nativos (C++ / señales POSIX) para Pulso Cívico.
 *
 * Propósito y lógica:
 * - Instala manejadores para `SIGSEGV`, `SIGABRT`, `SIGBUS` y `SIGFPE` que guardan
 *   la causa exacta en `<filesDir>/last_crash.log` de forma segura (sin asignaciones
 *   dinámicas dentro del manejador de señal) para mostrarla en `CrashReportActivity`
 *   al reabrir la aplicación.
 * - Permite también persistir reportes controlados (p. ej. fallo de Vulkan 1.1).
 */

#include <string>

namespace CrashGuard {

void Install(const std::string& files_dir);
void WriteReport(const std::string& files_dir, const std::string& title, const std::string& details);
std::string ConsumeLastCrashReport(const std::string& files_dir);
void SetBreadcrumb(const char* text);
std::string GetBreadcrumb();

} // namespace CrashGuard

#endif // CRASH_GUARD_H
