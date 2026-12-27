// The Rust core, as seen from Swift. The other side is src/ffi.rs.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

void pl_free(char *text);
bool pl_open(const char *path);
void pl_start(void (*changed)(void));
void pl_facts(uint64_t cpu_idle, uint64_t cpu_total, uint32_t ram, int32_t battery,
              uint64_t uptime_s, uint32_t idle_s, const char *running);
int64_t pl_evaluate(void);
char *pl_do(const char *command, int64_t number, const char *text);
char *pl_tr(const char *text);
char *pl_login(void);
char *pl_login_wait(void);
char *pl_banner(const char *profile);
char *pl_sha256(const uint8_t *data, size_t length);
char *pl_options(void);
char *pl_snapshot(void);
