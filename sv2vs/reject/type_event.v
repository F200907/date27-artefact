// expect: type 'event' has no IR representation
// A named event is a synchronisation object with its own trigger/wait pair;
// the IR's `event` head is a sensitivity list over declared variables.
module top;
  event e;
  initial -> e;
endmodule
