// A small design for the tests: a lamp that blinks, a button, a serial line that says what happens, a colour lamp that
// is dimmed, and one of each of the larger cells. For an iCE40UP5K in the package SG48 with a clock of 12 MHz.

module lamps (input clk, input button_n, input rx, output tx, output red_n, output green_n, output [2:0] rgb);
	reg [2:0] starts = 0;
	wire go = &starts;
	always @(posedge clk) if (!go) starts <= starts + 1;

	// Twice a second would be too slow for a test.
	reg [15:0] count = 0;
	always @(posedge clk) count <= count + 1;
	assign red_n = count[15];

	reg [1:0] seen = 3;
	always @(posedge clk) seen <= {seen[0], button_n};
	assign green_n = seen[1];

	// What it says lies in a memory.
	reg [7:0] words [0:511];
	integer k;
	initial begin
		for (k = 0; k < 512; k = k + 1) words[k] = 0;
		{words[0], words[1], words[2], words[3], words[4], words[5]} = "Ready\n";
		{words[16], words[17], words[18], words[19], words[20], words[21], words[22], words[23]} = "Pressed\n";
	end
	reg [8:0] at = 0;
	reg [7:0] word;
	always @(posedge clk) word <= words[at];

	// 115200 bits a second.
	reg [6:0] tick = 0;
	reg [3:0] bits = 0;
	reg [9:0] out = 10'h3FF;
	reg [1:0] waits = 3;
	reg was = 1;
	reg echoes = 0;
	assign tx = out[0];
	always @(posedge clk) begin
		if (waits != 0) waits <= waits - 1;
		if (bits != 0) begin
			tick <= tick == 103 ? 0 : tick + 1;
			if (tick == 103) begin
				out <= {1'b1, out[9:1]};
				bits <= bits - 1;
			end
		end else if (echoes) begin
			out <= {1'b1, heard ^ 8'h20, 1'b0};
			bits <= 10;
			echoes <= 0;
		end else if (waits == 0 && go && word != 0) begin
			out <= {1'b1, word, 1'b0};
			bits <= 10;
			at <= at + 1;
			waits <= 3;
		end
		was <= seen[1];
		if (was && !seen[1]) begin
			at <= 16;
			waits <= 3;
		end
		if (has) echoes <= 1;
	end

	// It gives each letter back, a small one as a large one.
	reg [1:0] line = 3;
	reg [6:0] wait_in = 0;
	reg [3:0] left = 0;
	reg [7:0] heard = 0;
	reg has = 0;
	always @(posedge clk) begin
		line <= {line[0], rx};
		has <= 0;
		if (left == 0) begin
			if (!line[1]) begin
				left <= 10;
				wait_in <= 52;
			end
		end else if (wait_in != 0) wait_in <= wait_in - 1;
		else begin
			wait_in <= 103;
			left <= left - 1;
			if (left < 10 && left > 1) heard <= {line[1], heard[7:1]};
			if (left == 1) has <= line[1];
		end
	end

	// A product and a large memory take part in the third colour.
	wire [31:0] product;
	SB_MAC16 #(.A_REG(1'b1), .B_REG(1'b1), .TOPOUTPUT_SELECT(2'b11), .BOTOUTPUT_SELECT(2'b11), .PIPELINE_16x16_MULT_REG2(1'b1))
	multiplies (.CLK(clk), .CE(1'b1), .A(count), .B({count[7:0], count[15:8]}), .O(product), .C(16'b0), .D(16'b0), .AHOLD(1'b0), .BHOLD(1'b0),
		.CHOLD(1'b0), .DHOLD(1'b0), .IRSTTOP(1'b0), .IRSTBOT(1'b0), .ORSTTOP(1'b0), .ORSTBOT(1'b0), .OLOADTOP(1'b0), .OLOADBOT(1'b0),
		.ADDSUBTOP(1'b0), .ADDSUBBOT(1'b0), .OHOLDTOP(1'b0), .OHOLDBOT(1'b0), .CI(1'b0), .ACCUMCI(1'b0), .SIGNEXTIN(1'b0));
	wire [15:0] kept;
	reg was_written = 0;
	always @(posedge clk) if (&count[7:0]) was_written <= 1;
	SB_SPRAM256KA holds (.CLOCK(clk), .ADDRESS({6'b0, count[7:0]}), .DATAIN(product[23:8]), .MASKWREN(4'hF), .WREN(!was_written), .CHIPSELECT(1'b1),
		.STANDBY(1'b0), .SLEEP(1'b0), .POWEROFF(1'b1), .DATAOUT(kept));
	reg odd = 0;
	always @(posedge clk) odd <= was_written & ^kept;

	wire [2:0] lit = {odd & count[1], count[2:0] == 0 && count[14], count[2:0] == 0 && !count[14]};
	SB_RGBA_DRV #(.CURRENT_MODE("0b1"), .RGB0_CURRENT("0b000011"), .RGB1_CURRENT("0b000011"), .RGB2_CURRENT("0b000011"))
	drives (.CURREN(1'b1), .RGBLEDEN(1'b1), .RGB0PWM(lit[0]), .RGB1PWM(lit[1]), .RGB2PWM(lit[2]), .RGB0(rgb[0]), .RGB1(rgb[1]), .RGB2(rgb[2]));
endmodule
