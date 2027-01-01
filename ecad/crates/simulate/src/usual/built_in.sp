* The models that symbols of KiCad's call built in, written anew: same names, pins and parameters.

* The voltage between two points, against ground.
.subckt kicad_builtin_vdiff in+ in- out
E1 out 0 in+ in- 1
.ends

* A resistor against overvoltage: no current up to a voltage, then a small resistance.
.subckt kicad_builtin_varistor A B threshold=1k rdyn=1 rleak=100MEG
B1 A B I=(max(v(A,B)-{threshold},0)+min(v(A,B)+{threshold},0))/{rdyn}
R1 A B {rleak}
.ends

* An operational amplifier with one pole at POLE hertz, GAIN below it, VOFF volts of offset and ROUT ohms at its
* output, which stays between the supplies.
.subckt kicad_builtin_opamp in+ in- vcc vee out params: POLE=20 GAIN=20k VOFF=10m ROUT=10
B1 0 x I=(v(in+,in-)+{VOFF})*1m
R1 x 0 {1k*GAIN}
C1 x 0 {1/(6.283185307*POLE*1k*GAIN)}
E1 high 0 vcc 0 1
E2 low 0 vee 0 1
D1 x high limit
D2 low x limit
E3 y 0 x 0 1
R2 y out {ROUT}
.model limit D(n=0.01)
.ends

.subckt kicad_builtin_opamp_dual out1 in1- in1+ vee in2+ in2- out2 vcc params: POLE=20 GAIN=20k VOFF=10m ROUT=10
X1 in1+ in1- vcc vee out1 kicad_builtin_opamp POLE={POLE} GAIN={GAIN} VOFF={VOFF} ROUT={ROUT}
X2 in2+ in2- vcc vee out2 kicad_builtin_opamp POLE={POLE} GAIN={GAIN} VOFF={VOFF} ROUT={ROUT}
.ends

.subckt kicad_builtin_opamp_quad out1 in1- in1+ vcc in2+ in2- out2 out3 in3- in3+ vee in4+ in4- out4 params: POLE=20 GAIN=20k VOFF=10m ROUT=10
X1 in1+ in1- vcc vee out1 kicad_builtin_opamp POLE={POLE} GAIN={GAIN} VOFF={VOFF} ROUT={ROUT}
X2 in2+ in2- vcc vee out2 kicad_builtin_opamp POLE={POLE} GAIN={GAIN} VOFF={VOFF} ROUT={ROUT}
X3 in3+ in3- vcc vee out3 kicad_builtin_opamp POLE={POLE} GAIN={GAIN} VOFF={VOFF} ROUT={ROUT}
X4 in4+ in4- vcc vee out4 kicad_builtin_opamp POLE={POLE} GAIN={GAIN} VOFF={VOFF} ROUT={ROUT}
.ends

* Two potentiometers on one shaft.
.subckt pot_dual r1A wA r0A r1B wB r0B params: Rtot=1k wpos=0.4
R1 r0A wA {max(Rtot*wpos,1m)}
R2 wA r1A {max(Rtot*(1-wpos),1m)}
R3 r0B wB {max(Rtot*wpos,1m)}
R4 wB r1B {max(Rtot*(1-wpos),1m)}
.ends
