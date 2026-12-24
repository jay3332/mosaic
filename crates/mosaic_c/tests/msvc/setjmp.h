#pragma once
typedef struct { double all[32]; } jmp_buf[1];
int _setjmp(jmp_buf to);
#define setjmp _setjmp
__declspec(noreturn) void longjmp(jmp_buf to, int value);
