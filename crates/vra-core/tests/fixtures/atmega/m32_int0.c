// ATmega32 test: counts falling edges on INT0 (PD2, button to ground) and
// shows the count on port B.
// Built with: avr-gcc -mmcu=atmega32 -DF_CPU=8000000UL -Os
#include <avr/io.h>
#include <avr/interrupt.h>

volatile uint8_t count;
ISR(INT0_vect) { count++; }

int main(void) {
    DDRB = 0xFF;
    PORTD = (1 << PD2);          // pull-up on the button pin
    MCUCR = (1 << ISC01);        // falling edge
    GICR = (1 << INT0);
    sei();
    for (;;) PORTB = count;
}
