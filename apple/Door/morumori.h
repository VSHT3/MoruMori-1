// The door into the engine (src/library.rs). One engine a program.
#pragma once

// Starts the engine. `hear` is called with every line it prints, from the
// engine's own threads; the line is gone when `hear` returns.
void morumori_start(void (*hear)(void *context, const char *line), void *context);

// Gives the engine one line of UCI. One word is ours: `board e2e4 e7e5` is
// answered at once, on the caller's thread, also while the engine thinks:
//   board <pieces as in a FEN> <w|b> <check|quiet> moves <uci>=<san> ...
//         played <san> ... [end <why the game is over, in words>]
// or `board error <why>`.
void morumori_send(const char *line);

// Ends the engine and returns when it is gone. Not from inside `hear`.
void morumori_stop(void);
