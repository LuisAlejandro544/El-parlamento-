/*
 * Implementación de CrashGuard con `sigaction` async-signal-safe.
 *
 * Propósito y lógica:
 * - Escribe el motivo exacto del fallo en `<filesDir>/last_crash.log` mediante
 *   llamadas POSIX directas (`open`, `write`, `close`).
 */

#include "crash_guard.h"

#include <atomic>
#include <csignal>
#include <cstring>
#include <fcntl.h>
#include <fstream>
#include <sstream>
#include <unistd.h>

namespace {

char g_crash_path[512] = { 0 };
std::atomic<uint64_t> g_crumb_seq{ 0 };
char g_crumb_buf[160] = "inicio";
struct sigaction g_prev_segv {};
struct sigaction g_prev_abrt {};
struct sigaction g_prev_bus {};
struct sigaction g_prev_fpe {};

const char* SignalName(int sig) {
    switch (sig) {
        case SIGSEGV: return "SIGSEGV (Acceso inválido a memoria)";
        case SIGABRT: return "SIGABRT (Aborto nativo C++/Rust)";
        case SIGBUS: return "SIGBUS (Alineación o bus de memoria inválido)";
        case SIGFPE: return "SIGFPE (Error aritmético)";
        default: return "SIGNAL desconocida";
    }
}

void WriteAll(int fd, const char* str) {
    if (fd < 0 || !str) return;
    size_t len = std::strlen(str);
    (void)::write(fd, str, len);
}

void HandleFatalSignal(int sig, siginfo_t* info, void* /*ctx*/) {
    if (g_crash_path[0] != '\0') {
        int fd = ::open(g_crash_path, O_CREAT | O_WRONLY | O_TRUNC, 0644);
        if (fd >= 0) {
            WriteAll(fd, "FALLO NATIVO CAPTURADO\n");
            WriteAll(fd, "Señal: ");
            WriteAll(fd, SignalName(sig));
            WriteAll(fd, "\n");
            if (info) {
                char buf[96];
                uintptr_t addr = reinterpret_cast<uintptr_t>(info->si_addr);
                // Conversión hexadecimal manual async-signal-safe
                const char* hex = "0123456789abcdef";
                std::strcpy(buf, "Dirección fallo: 0x");
                size_t pos = std::strlen(buf);
                for (int shift = static_cast<int>(sizeof(uintptr_t) * 8) - 4; shift >= 0; shift -= 4) {
                    buf[pos++] = hex[(addr >> shift) & 0xF];
                }
                buf[pos++] = '\n';
                buf[pos] = '\0';
                WriteAll(fd, buf);
            }
            WriteAll(fd, "Última acción nativa: ");
            WriteAll(fd, g_crumb_buf);
            WriteAll(fd, "\n");
            WriteAll(fd, "Reabre la aplicación para ver y copiar los detalles o cambiar a OpenGL ES 3.0.\n");
            ::close(fd);
        }
    }

    // Restaura el manejador por defecto y relanza la señal
    struct sigaction def {};
    def.sa_handler = SIG_DFL;
    sigemptyset(&def.sa_mask);
    sigaction(sig, &def, nullptr);
    raise(sig);
}

} // namespace

namespace CrashGuard {

void Install(const std::string& files_dir) {
    std::string path = files_dir + "/last_crash.log";
    if (path.size() >= sizeof(g_crash_path)) return;
    std::strncpy(g_crash_path, path.c_str(), sizeof(g_crash_path) - 1);

    struct sigaction sa {};
    sa.sa_sigaction = HandleFatalSignal;
    sa.sa_flags = SA_SIGINFO | SA_RESETHAND;
    sigemptyset(&sa.sa_mask);

    sigaction(SIGSEGV, &sa, &g_prev_segv);
    sigaction(SIGABRT, &sa, &g_prev_abrt);
    sigaction(SIGBUS, &sa, &g_prev_bus);
    sigaction(SIGFPE, &sa, &g_prev_fpe);
}

void WriteReport(const std::string& files_dir, const std::string& title, const std::string& details) {
    std::string path = files_dir + "/last_crash.log";
    std::ofstream ofs(path, std::ios::binary | std::ios::trunc);
    if (!ofs.is_open()) return;
    ofs << title << "\n\n" << details << "\n";
}

std::string ConsumeLastCrashReport(const std::string& files_dir) {
    std::string path = files_dir + "/last_crash.log";
    std::ifstream ifs(path, std::ios::binary);
    if (!ifs.is_open()) return {};
    std::ostringstream oss;
    oss << ifs.rdbuf();
    ifs.close();
    ::unlink(path.c_str());
    return oss.str();
}

void SetBreadcrumb(const char* text) {
    if (!text) return;
    g_crumb_seq.fetch_add(1, std::memory_order_acq_rel);
    size_t i = 0;
    for (; i + 1 < sizeof(g_crumb_buf) && text[i] != '\0'; ++i) {
        g_crumb_buf[i] = text[i];
    }
    g_crumb_buf[i] = '\0';
    g_crumb_seq.fetch_add(1, std::memory_order_release);
}

std::string GetBreadcrumb() {
    char snap[sizeof(g_crumb_buf)];
    for (int attempt = 0; attempt < 4; ++attempt) {
        uint64_t s1 = g_crumb_seq.load(std::memory_order_acquire);
        if ((s1 & 1ULL) != 0ULL) continue;
        std::memcpy(snap, g_crumb_buf, sizeof(snap));
        snap[sizeof(snap) - 1] = '\0';
        uint64_t s2 = g_crumb_seq.load(std::memory_order_acquire);
        if (s1 == s2) return std::string(snap);
    }
    return "no disponible (hilo actualizando)";
}

} // namespace CrashGuard
