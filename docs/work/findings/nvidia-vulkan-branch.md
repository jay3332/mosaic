# Two wrong results and a crash in NVIDIA's compiler for Vulkan

Four compute shaders of 10 to 20 lines, for NVIDIA. Two of them give wrong whole numbers without any message, and the other two end the process that makes
the pipeline. All are valid for `spirv-val`, and none does anything that Vulkan leaves undefined.

| | Shader | What happens |
| --- | --- | --- |
| 1 | `branch.comp`: a short `if` that changes two variables, one from the other | Wrong whenever the condition is true: 32 of 64 rows |
| 2 | `product.comp`: `((x * x) & 255) + x` where `x` is a product plus 8 | The product is missing: 48 of 64 rows are wrong. The same can make a loop endless, and then the device is lost |
| 3 | `sum.comp`: `for (int i = 0; i < m; i++) { sum += i; }` | `vkCreateComputePipelines` ends with SIGILL |
| 4 | `loops.comp`: a loop to `i & 3` in a loop over `i` | The same, also from a page with WebGPU |

Seen with an NVIDIA RTX PRO 6000 Blackwell Max-Q Workstation Edition and driver 580.159.04 on Linux (x86-64), on 25 December 2026. Other cards and
drivers weren't tried. `VK_PIPELINE_CREATE_DISABLE_OPTIMIZATION_BIT` changes none of the four (`NO_OPT=1 ./run …`).

It doesn't depend on who writes the SPIR-V: 1, 2 and 4 happen through glslang, naga and Tint (WebGPU in Chrome). 3 happens through glslang, while naga and Tint give each loop a
bound of its own, and then it is right. Programs like 1 are right in OpenGL with the same driver, with Mesa's lavapipe, and in CUDA through `ptxas` (none of 6,606 was wrong). Programs like 4 are
right in OpenGL. 2 and 3 weren't tried in any of these.

## How to run them

`run.c` at the end needs nothing but Vulkan. It makes one buffer with 64 numbers, runs the shader once for each, and compares with the same computation in C.

```sh
cc run.c -o run -lvulkan
glslang -V branch.comp -o branch.spv        # or: spirv-as --target-env vulkan1.0 branch.spvasm -o branch.spv
./run branch.spv
```

The texts below are from glslang 16.7.0 (Vulkan SDK 1.4.370.0) without optimization.

## 1. An old value is read after it was overwritten

```glsl
#version 450
layout(local_size_x = 1) in;
layout(std430, binding = 0) buffer Numbers { int n[]; };

void main() {
  uint row = gl_GlobalInvocationID.x;
  int b = n[row];
  bool d = (row & 1u) != 0u;
  int s = b;
  int y = b >> 16;
  int z = b ^ 7;
  if (d) {
    s = s + z;
    y = s + 5;
  }
  n[row] = (y * 4) ^ s;
}
```

If `d` is true, `y` has to be `b + z + 5`. It is `b + z + z + 5`:

```
row 1, number 3c6ef362: adee8e03, and 9baa7df7 is right
row 3, number 78dde6c4: 5bdd1cbb, and 3754fbb7 is right
row 5, number b54cda26: 15038df3, and c0ff6577 is right
row 7, number f1bbcd88: b7ba39bb, and 6ea9f767 is right
32 of 64 rows are wrong
```

The machine code in the pipeline cache, through `nvdisasm -b SM120`, shows why. `R1` is `b` and `s`, `R4` is `z`, `R5` is `y`, and `P1` is `d`:

```
@!P1 SHF.R.S32.HI  R5, RZ, 0x10, R1
 @P1 IMAD.IADD.U32 R1, R1, 0x1, R4         s = s + z, into the same register
 @P1 IADD3         R5, PT, PT, R1, 0x5, R4 y = (s + z) + 5 as one instruction, but R1 has the new s already
```

So the branch became instructions with a condition, the old and the new `s` got one register, and `s + z` and `+ 5` were still joined as if the old `s` was there.

What we know from thousands of random programs like this one:

- It needs a branch that changes at least two values, and one has to be computed from another one that changes. What follows an early `break`, `continue`
  or `return` counts as a side of the branch, also in the next rounds of the loop. Two branches with the same condition count as one, also if they are in two
  functions that are called one after the other, and so do two of which one sets what the other asks: `if (d) { s = s + z; f = 1; } if (f == 1) { y = s + 5; }`.
- Of 1,200 random programs of one kind, 2 to 16 are wrong, with whole numbers and with `float`. `if`, `select` and `switch` end alike.
- `spirv-opt -O` moves it: this shader is right afterwards, and others are still wrong.
- It's right if the branch has a memory barrier for the subgroup, or a store that never happens.

<details>
<summary>The same as SPIR-V</summary>

```
               OpCapability Shader
          %1 = OpExtInstImport "GLSL.std.450"
               OpMemoryModel Logical GLSL450
               OpEntryPoint GLCompute %main "main" %gl_GlobalInvocationID
               OpExecutionMode %main LocalSize 1 1 1
               OpSource GLSL 450
               OpName %main "main"
               OpName %row "row"
               OpName %gl_GlobalInvocationID "gl_GlobalInvocationID"
               OpName %b "b"
               OpName %Numbers "Numbers"
               OpMemberName %Numbers 0 "n"
               OpName %_ ""
               OpName %d "d"
               OpName %s "s"
               OpName %y "y"
               OpName %z "z"
               OpDecorate %gl_GlobalInvocationID BuiltIn GlobalInvocationId
               OpDecorate %_runtimearr_int ArrayStride 4
               OpDecorate %Numbers BufferBlock
               OpMemberDecorate %Numbers 0 Offset 0
               OpDecorate %_ Binding 0
               OpDecorate %_ DescriptorSet 0
               OpDecorate %gl_WorkGroupSize BuiltIn WorkgroupSize
       %void = OpTypeVoid
          %3 = OpTypeFunction %void
       %uint = OpTypeInt 32 0
%_ptr_Function_uint = OpTypePointer Function %uint
     %v3uint = OpTypeVector %uint 3
%_ptr_Input_v3uint = OpTypePointer Input %v3uint
%gl_GlobalInvocationID = OpVariable %_ptr_Input_v3uint Input
     %uint_0 = OpConstant %uint 0
%_ptr_Input_uint = OpTypePointer Input %uint
        %int = OpTypeInt 32 1
%_ptr_Function_int = OpTypePointer Function %int
%_runtimearr_int = OpTypeRuntimeArray %int
    %Numbers = OpTypeStruct %_runtimearr_int
%_ptr_Uniform_Numbers = OpTypePointer Uniform %Numbers
          %_ = OpVariable %_ptr_Uniform_Numbers Uniform
      %int_0 = OpConstant %int 0
%_ptr_Uniform_int = OpTypePointer Uniform %int
       %bool = OpTypeBool
%_ptr_Function_bool = OpTypePointer Function %bool
     %uint_1 = OpConstant %uint 1
     %int_16 = OpConstant %int 16
      %int_7 = OpConstant %int 7
      %int_5 = OpConstant %int 5
      %int_4 = OpConstant %int 4
%gl_WorkGroupSize = OpConstantComposite %v3uint %uint_1 %uint_1 %uint_1
       %main = OpFunction %void None %3
          %5 = OpLabel
        %row = OpVariable %_ptr_Function_uint Function
          %b = OpVariable %_ptr_Function_int Function
          %d = OpVariable %_ptr_Function_bool Function
          %s = OpVariable %_ptr_Function_int Function
          %y = OpVariable %_ptr_Function_int Function
          %z = OpVariable %_ptr_Function_int Function
         %14 = OpAccessChain %_ptr_Input_uint %gl_GlobalInvocationID %uint_0
         %15 = OpLoad %uint %14
               OpStore %row %15
         %24 = OpLoad %uint %row
         %26 = OpAccessChain %_ptr_Uniform_int %_ %int_0 %24
         %27 = OpLoad %int %26
               OpStore %b %27
         %31 = OpLoad %uint %row
         %33 = OpBitwiseAnd %uint %31 %uint_1
         %34 = OpINotEqual %bool %33 %uint_0
               OpStore %d %34
         %36 = OpLoad %int %b
               OpStore %s %36
         %38 = OpLoad %int %b
         %40 = OpShiftRightArithmetic %int %38 %int_16
               OpStore %y %40
         %42 = OpLoad %int %b
         %44 = OpBitwiseXor %int %42 %int_7
               OpStore %z %44
         %45 = OpLoad %bool %d
               OpSelectionMerge %47 None
               OpBranchConditional %45 %46 %47
         %46 = OpLabel
         %48 = OpLoad %int %s
         %49 = OpLoad %int %z
         %50 = OpIAdd %int %48 %49
               OpStore %s %50
         %51 = OpLoad %int %s
         %53 = OpIAdd %int %51 %int_5
               OpStore %y %53
               OpBranch %47
         %47 = OpLabel
         %54 = OpLoad %uint %row
         %55 = OpLoad %int %y
         %57 = OpIMul %int %55 %int_4
         %58 = OpLoad %int %s
         %59 = OpBitwiseXor %int %57 %58
         %60 = OpAccessChain %_ptr_Uniform_int %_ %int_0 %54
               OpStore %60 %59
               OpReturn
               OpFunctionEnd
```

</details>

## 2. A product is missing

There is no branch here.

```glsl
#version 450
layout(local_size_x = 1) in;
layout(std430, binding = 0) buffer Numbers { int n[]; };

void main() {
  uint row = gl_GlobalInvocationID.x;
  int b = n[row];
  int c = int(row) + 3;
  int x = b * c + 8;
  n[row] = ((x * x) & 255) + x;
}
```

What comes out is `x` alone:

```
row 0, number 9e3779b1: daa66d1b, and daa66df4 is right
row 2, number daa66d13: 45402167, and 454021d8 is right
row 4, number 17156075: a195a33b, and a195a3d4 is right
row 5, number b54cda26: aa66d138, and aa66d178 is right
48 of 64 rows are wrong
```

The machine code computes `b * c + 8` with one `IMAD` and stores that. `(x * x) & 255` isn't there, as if it was known to be 0. It is, for the rows that are
right.

It is common. Of 1,200 random programs that multiply variables with each other, add constants and mask, 22 were wrong with two to four variables, and 57 with up to five variables and more statements. Of 600 programs with five
statements such as `x = y * z + 8` or `x = y * y + x`, 53 were wrong through glslang, and 63 of 600 others in Chrome. All of these have only whole numbers, no branch and no loop.

These are some of the smallest ones, where `b`, `c` and `d` come from the buffer:

```glsl
x = b * c + 8;     r = ((x * x) & 255) + x;
x = b * 5 + 8;     r = ((x * x) & 255) + x;
x = b * c + 65536; r = x * x + x;
x = b * c;         y = b + 256; r = y * y + x;
x = b + 8;         x = x * x + 8; x = x * x; r = x + (b - c);   // gives b - c
```

Both factors are a sum with a constant each time. The masks say more. We tried 1 to 32 bits in `((x * y) & mask) + x` with `x = b * c + K1` and `y = b * e + K2`. If `K1` and `K2` end with n1 and n2 zero
bits, the product is missing for every mask of up to 2 * (n1 + n2) bits:

| K1 and K2 | 2, 2 | 4, 4 | 8, 1 | 8, 8 | 8, 16 | 16, 16 | 256, 256 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Missing up to | 4 bits | 8 | 6 | 12 | 14 | 16 | all 32 |

Nothing is known of `b * c`, so no bit of the product is certain. It looks as if the compiler counts the zero bits at the end of `a + K` as it would for `a * K`, by adding those of `a` and `K`, and takes that twice. Only
the smaller of the two numbers is certain. `x = (b + 4) * (c + 1) + 4` fits that as well: `x * x` is missing for up to 24 bits.

The compiler makes such products itself, too:

```glsl
x = b * e + 8; r = ((x * c + x * 8) & 255) + x;             // as x * (c + 8)
if (e == 8) { x = b * c + e; r = ((x * x) & 255) + x; }     // e is 8 there, also after e > 7 && e < 9
for (int i = 0; i < (c & 7); i++) { r += b * e + 65536; }   // as (rounds - 1) * v + v: r is v for 2 to 7 rounds
```

In the shader above, `b + 8` in place of `b * c + 8` is right, and so are `^ x` or another variable in place of the last `+ x`. It's right if one of the factors has no constant in it, and if every factor that isn't straight from the
buffer goes through `^ u`, where `u` is a 0 from a uniform. We tried that with thousands of random programs, and only sums over a loop as above were still wrong.

<details>
<summary>The same as SPIR-V</summary>

```
               OpCapability Shader
          %1 = OpExtInstImport "GLSL.std.450"
               OpMemoryModel Logical GLSL450
               OpEntryPoint GLCompute %main "main" %gl_GlobalInvocationID
               OpExecutionMode %main LocalSize 1 1 1
               OpSource GLSL 450
               OpName %main "main"
               OpName %row "row"
               OpName %gl_GlobalInvocationID "gl_GlobalInvocationID"
               OpName %b "b"
               OpName %Numbers "Numbers"
               OpMemberName %Numbers 0 "n"
               OpName %_ ""
               OpName %c "c"
               OpName %x "x"
               OpDecorate %gl_GlobalInvocationID BuiltIn GlobalInvocationId
               OpDecorate %_runtimearr_int ArrayStride 4
               OpDecorate %Numbers BufferBlock
               OpMemberDecorate %Numbers 0 Offset 0
               OpDecorate %_ Binding 0
               OpDecorate %_ DescriptorSet 0
               OpDecorate %gl_WorkGroupSize BuiltIn WorkgroupSize
       %void = OpTypeVoid
          %3 = OpTypeFunction %void
       %uint = OpTypeInt 32 0
%_ptr_Function_uint = OpTypePointer Function %uint
     %v3uint = OpTypeVector %uint 3
%_ptr_Input_v3uint = OpTypePointer Input %v3uint
%gl_GlobalInvocationID = OpVariable %_ptr_Input_v3uint Input
     %uint_0 = OpConstant %uint 0
%_ptr_Input_uint = OpTypePointer Input %uint
        %int = OpTypeInt 32 1
%_ptr_Function_int = OpTypePointer Function %int
%_runtimearr_int = OpTypeRuntimeArray %int
    %Numbers = OpTypeStruct %_runtimearr_int
%_ptr_Uniform_Numbers = OpTypePointer Uniform %Numbers
          %_ = OpVariable %_ptr_Uniform_Numbers Uniform
      %int_0 = OpConstant %int 0
%_ptr_Uniform_int = OpTypePointer Uniform %int
      %int_3 = OpConstant %int 3
      %int_8 = OpConstant %int 8
    %int_255 = OpConstant %int 255
     %uint_1 = OpConstant %uint 1
%gl_WorkGroupSize = OpConstantComposite %v3uint %uint_1 %uint_1 %uint_1
       %main = OpFunction %void None %3
          %5 = OpLabel
        %row = OpVariable %_ptr_Function_uint Function
          %b = OpVariable %_ptr_Function_int Function
          %c = OpVariable %_ptr_Function_int Function
          %x = OpVariable %_ptr_Function_int Function
         %14 = OpAccessChain %_ptr_Input_uint %gl_GlobalInvocationID %uint_0
         %15 = OpLoad %uint %14
               OpStore %row %15
         %24 = OpLoad %uint %row
         %26 = OpAccessChain %_ptr_Uniform_int %_ %int_0 %24
         %27 = OpLoad %int %26
               OpStore %b %27
         %29 = OpLoad %uint %row
         %30 = OpBitcast %int %29
         %32 = OpIAdd %int %30 %int_3
               OpStore %c %32
         %34 = OpLoad %int %b
         %35 = OpLoad %int %c
         %36 = OpIMul %int %34 %35
         %38 = OpIAdd %int %36 %int_8
               OpStore %x %38
         %39 = OpLoad %uint %row
         %40 = OpLoad %int %x
         %41 = OpLoad %int %x
         %42 = OpIMul %int %40 %41
         %44 = OpBitwiseAnd %int %42 %int_255
         %45 = OpLoad %int %x
         %46 = OpIAdd %int %44 %45
         %47 = OpAccessChain %_ptr_Uniform_int %_ %int_0 %39
               OpStore %47 %46
               OpReturn
               OpFunctionEnd
```

</details>

### The same can take away the end of a loop

**This one can hang the card until the driver ends it, so we only read its machine code.**

```glsl
#version 450
layout(local_size_x = 1) in;
layout(std430, binding = 0) buffer Numbers { int n[]; };

void main() {
  uint row = gl_GlobalInvocationID.x;
  int b = n[row];
  int c = int(row) + 3;
  int sum = 0;
  for (int i = 0; i < 1000; i++) {
    int x = b * c + 8;
    sum = (sum ^ (((x * x) & 255) + i)) * 5;
  }
  n[row] = sum;
}
```

The compiler takes `(x * x) & 255` for 0, so `((x * x) & 255) + i` and `i` are the same number for it, and it goes on counting from the first one. The loop makes 8 rounds at once, and `R4` is `(x * x) & 255`:

```
IADD3 R1, PT, PT, R4, 0x8, R1            i = ((x * x) & 255) + 8 + i
ISETP.EQ.U32.AND P1, PT, R1, 0x3e8, PT   until i == 1000
@!P1 BRA 0x110
```

Unless the masked product is 0, `i` can go past 1000, and then the loop goes on until `i` comes to it by chance. A random program with such a loop, through naga, ended with `VK_ERROR_DEVICE_LOST`. The counter is right with `^ u` on `x` as above, with a
constant that isn't even, and with a mask of so many bits that not all of them are taken for 0.

## 3. A sum over the counter of a loop ends the process

```glsl
#version 450
layout(local_size_x = 1) in;
layout(std430, binding = 0) buffer Numbers { int n[]; };

void main() {
  uint row = gl_GlobalInvocationID.x;
  int m = n[row] & 1023;
  int sum = 0;
  for (int i = 0; i < m; i++) {
    sum += i;
  }
  n[row] = sum;
}
```

```
vkCreateComputePipelines ends the process with SIGILL
```

The end of the loop only has to be unknown: `b & 7`, `b & 1023`, `min(b & 65535, 100)` and the number of the row all do it. `sum += i * i` does it as well, and so does `sum += v; v += 1`. A constant end is fine, and so are
`sum += i * 2`, `sum += b` and `sum += v; v += 2`.

We only see it from outside, but it looks as if the compiler puts a formula in place of the loop, `m * (m - 1) / 2`, whose product needs 33 bits, and then can't make code for a number of that size. `sum += i * 2` needs no
division by 2.

<details>
<summary>The same as SPIR-V</summary>

```
               OpCapability Shader
          %1 = OpExtInstImport "GLSL.std.450"
               OpMemoryModel Logical GLSL450
               OpEntryPoint GLCompute %main "main" %gl_GlobalInvocationID
               OpExecutionMode %main LocalSize 1 1 1
               OpSource GLSL 450
               OpName %main "main"
               OpName %row "row"
               OpName %gl_GlobalInvocationID "gl_GlobalInvocationID"
               OpName %m "m"
               OpName %Numbers "Numbers"
               OpMemberName %Numbers 0 "n"
               OpName %_ ""
               OpName %sum "sum"
               OpName %i "i"
               OpDecorate %gl_GlobalInvocationID BuiltIn GlobalInvocationId
               OpDecorate %_runtimearr_int ArrayStride 4
               OpDecorate %Numbers BufferBlock
               OpMemberDecorate %Numbers 0 Offset 0
               OpDecorate %_ Binding 0
               OpDecorate %_ DescriptorSet 0
               OpDecorate %gl_WorkGroupSize BuiltIn WorkgroupSize
       %void = OpTypeVoid
          %3 = OpTypeFunction %void
       %uint = OpTypeInt 32 0
%_ptr_Function_uint = OpTypePointer Function %uint
     %v3uint = OpTypeVector %uint 3
%_ptr_Input_v3uint = OpTypePointer Input %v3uint
%gl_GlobalInvocationID = OpVariable %_ptr_Input_v3uint Input
     %uint_0 = OpConstant %uint 0
%_ptr_Input_uint = OpTypePointer Input %uint
        %int = OpTypeInt 32 1
%_ptr_Function_int = OpTypePointer Function %int
%_runtimearr_int = OpTypeRuntimeArray %int
    %Numbers = OpTypeStruct %_runtimearr_int
%_ptr_Uniform_Numbers = OpTypePointer Uniform %Numbers
          %_ = OpVariable %_ptr_Uniform_Numbers Uniform
      %int_0 = OpConstant %int 0
%_ptr_Uniform_int = OpTypePointer Uniform %int
   %int_1023 = OpConstant %int 1023
       %bool = OpTypeBool
      %int_1 = OpConstant %int 1
     %uint_1 = OpConstant %uint 1
%gl_WorkGroupSize = OpConstantComposite %v3uint %uint_1 %uint_1 %uint_1
       %main = OpFunction %void None %3
          %5 = OpLabel
        %row = OpVariable %_ptr_Function_uint Function
          %m = OpVariable %_ptr_Function_int Function
        %sum = OpVariable %_ptr_Function_int Function
          %i = OpVariable %_ptr_Function_int Function
         %14 = OpAccessChain %_ptr_Input_uint %gl_GlobalInvocationID %uint_0
         %15 = OpLoad %uint %14
               OpStore %row %15
         %24 = OpLoad %uint %row
         %26 = OpAccessChain %_ptr_Uniform_int %_ %int_0 %24
         %27 = OpLoad %int %26
         %29 = OpBitwiseAnd %int %27 %int_1023
               OpStore %m %29
               OpStore %sum %int_0
               OpStore %i %int_0
               OpBranch %32
         %32 = OpLabel
               OpLoopMerge %34 %35 None
               OpBranch %36
         %36 = OpLabel
         %37 = OpLoad %int %i
         %38 = OpLoad %int %m
         %40 = OpSLessThan %bool %37 %38
               OpBranchConditional %40 %33 %34
         %33 = OpLabel
         %41 = OpLoad %int %i
         %42 = OpLoad %int %sum
         %43 = OpIAdd %int %42 %41
               OpStore %sum %43
               OpBranch %35
         %35 = OpLabel
         %44 = OpLoad %int %i
         %46 = OpIAdd %int %44 %int_1
               OpStore %i %46
               OpBranch %32
         %34 = OpLabel
         %47 = OpLoad %uint %row
         %48 = OpLoad %int %sum
         %49 = OpAccessChain %_ptr_Uniform_int %_ %int_0 %47
               OpStore %49 %48
               OpReturn
               OpFunctionEnd
```

</details>

## 4. A loop in a loop ends the process, also in a browser

```glsl
#version 450
layout(local_size_x = 1) in;
layout(std430, binding = 0) buffer Numbers { int n[]; };

void main() {
  uint row = gl_GlobalInvocationID.x;
  int s = n[row];
  int m = s & 15;
  for (int i = 0; i < m; i++) {
    for (int j = 0; j < (i & 3); j++) {
      s += j;
    }
  }
  n[row] = s;
}
```

```
vkCreateComputePipelines ends the process with SIGILL
```

It happens if a loop can end at the last 2 to 4 bits of something that the loop around it counts. `if (j == (i & 7)) { break; }` in the inner loop does it too, in other
shaders. The end of the outer loop must not be known: with `i < 9` in place of `i < m` this one is fine. Five different bodies of the inner loop made no difference. Of 1,909 small functions with loops in
loops, 516 ended the process through naga and 348 through glslang.

This one also happens where each loop has a bound of its own, as naga and Tint write it. In a browser it ends the process for all graphics, so any page with WebGPU can do that.

<details>
<summary>The same as SPIR-V</summary>

```
               OpCapability Shader
          %1 = OpExtInstImport "GLSL.std.450"
               OpMemoryModel Logical GLSL450
               OpEntryPoint GLCompute %main "main" %gl_GlobalInvocationID
               OpExecutionMode %main LocalSize 1 1 1
               OpSource GLSL 450
               OpName %main "main"
               OpName %row "row"
               OpName %gl_GlobalInvocationID "gl_GlobalInvocationID"
               OpName %s "s"
               OpName %Numbers "Numbers"
               OpMemberName %Numbers 0 "n"
               OpName %_ ""
               OpName %m "m"
               OpName %i "i"
               OpName %j "j"
               OpDecorate %gl_GlobalInvocationID BuiltIn GlobalInvocationId
               OpDecorate %_runtimearr_int ArrayStride 4
               OpDecorate %Numbers BufferBlock
               OpMemberDecorate %Numbers 0 Offset 0
               OpDecorate %_ Binding 0
               OpDecorate %_ DescriptorSet 0
               OpDecorate %gl_WorkGroupSize BuiltIn WorkgroupSize
       %void = OpTypeVoid
          %3 = OpTypeFunction %void
       %uint = OpTypeInt 32 0
%_ptr_Function_uint = OpTypePointer Function %uint
     %v3uint = OpTypeVector %uint 3
%_ptr_Input_v3uint = OpTypePointer Input %v3uint
%gl_GlobalInvocationID = OpVariable %_ptr_Input_v3uint Input
     %uint_0 = OpConstant %uint 0
%_ptr_Input_uint = OpTypePointer Input %uint
        %int = OpTypeInt 32 1
%_ptr_Function_int = OpTypePointer Function %int
%_runtimearr_int = OpTypeRuntimeArray %int
    %Numbers = OpTypeStruct %_runtimearr_int
%_ptr_Uniform_Numbers = OpTypePointer Uniform %Numbers
          %_ = OpVariable %_ptr_Uniform_Numbers Uniform
      %int_0 = OpConstant %int 0
%_ptr_Uniform_int = OpTypePointer Uniform %int
     %int_15 = OpConstant %int 15
       %bool = OpTypeBool
      %int_3 = OpConstant %int 3
      %int_1 = OpConstant %int 1
     %uint_1 = OpConstant %uint 1
%gl_WorkGroupSize = OpConstantComposite %v3uint %uint_1 %uint_1 %uint_1
       %main = OpFunction %void None %3
          %5 = OpLabel
        %row = OpVariable %_ptr_Function_uint Function
          %s = OpVariable %_ptr_Function_int Function
          %m = OpVariable %_ptr_Function_int Function
          %i = OpVariable %_ptr_Function_int Function
          %j = OpVariable %_ptr_Function_int Function
         %14 = OpAccessChain %_ptr_Input_uint %gl_GlobalInvocationID %uint_0
         %15 = OpLoad %uint %14
               OpStore %row %15
         %24 = OpLoad %uint %row
         %26 = OpAccessChain %_ptr_Uniform_int %_ %int_0 %24
         %27 = OpLoad %int %26
               OpStore %s %27
         %29 = OpLoad %int %s
         %31 = OpBitwiseAnd %int %29 %int_15
               OpStore %m %31
               OpStore %i %int_0
               OpBranch %33
         %33 = OpLabel
               OpLoopMerge %35 %36 None
               OpBranch %37
         %37 = OpLabel
         %38 = OpLoad %int %i
         %39 = OpLoad %int %m
         %41 = OpSLessThan %bool %38 %39
               OpBranchConditional %41 %34 %35
         %34 = OpLabel
               OpStore %j %int_0
               OpBranch %43
         %43 = OpLabel
               OpLoopMerge %45 %46 None
               OpBranch %47
         %47 = OpLabel
         %48 = OpLoad %int %j
         %49 = OpLoad %int %i
         %51 = OpBitwiseAnd %int %49 %int_3
         %52 = OpSLessThan %bool %48 %51
               OpBranchConditional %52 %44 %45
         %44 = OpLabel
         %53 = OpLoad %int %j
         %54 = OpLoad %int %s
         %55 = OpIAdd %int %54 %53
               OpStore %s %55
               OpBranch %46
         %46 = OpLabel
         %56 = OpLoad %int %j
         %58 = OpIAdd %int %56 %int_1
               OpStore %j %58
               OpBranch %43
         %45 = OpLabel
               OpBranch %36
         %36 = OpLabel
         %59 = OpLoad %int %i
         %60 = OpIAdd %int %59 %int_1
               OpStore %i %60
               OpBranch %33
         %35 = OpLabel
         %61 = OpLoad %uint %row
         %62 = OpLoad %int %s
         %63 = OpAccessChain %_ptr_Uniform_int %_ %int_0 %61
               OpStore %63 %62
               OpReturn
               OpFunctionEnd
```

</details>

## run.c

```c
// cc run.c -o run -lvulkan
// ./run branch.spv, and the same with product.spv, sum.spv and loops.spv
#include <signal.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>
#include <vulkan/vulkan.h>

#define ROWS 64
#define OK(call) do { VkResult result = (call); if (result != VK_SUCCESS) { printf("%s gives %d\n", #call, result); exit(1); } } while (0)

// The same as main() in the shaders.
static unsigned expected(const char *name, unsigned row, unsigned b) {
  if (strstr(name, "branch")) {
    unsigned s = b, y = (unsigned)((int)b >> 16), z = b ^ 7;
    if (row & 1) { s = s + z; y = s + 5; }
    return (y * 4) ^ s;
  }
  if (strstr(name, "product")) {
    unsigned x = b * (row + 3) + 8;
    return ((x * x) & 255) + x;
  }
  if (strstr(name, "sum")) {
    unsigned m = b & 1023, sum = 0;
    for (unsigned i = 0; i < m; i++) sum += i;
    return sum;
  }
  for (unsigned i = 0, m = b & 15; i < m; i++) for (unsigned j = 0; j < (i & 3); j++) b += j;
  return b;
}

static void crashed(int signal) {
  (void)signal;
  const char text[] = "vkCreateComputePipelines ends the process with SIGILL\n";
  if (write(1, text, sizeof text - 1) < 0) _exit(3);
  _exit(2);
}

int main(int count, char **args) {
  if (count < 2) return 1;
  static unsigned code[1 << 16];
  FILE *file = fopen(args[1], "rb");
  if (!file) return 1;
  size_t size = fread(code, 1, sizeof code, file);

  VkApplicationInfo app = {.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_1};
  VkInstance instance;
  OK(vkCreateInstance(&(VkInstanceCreateInfo){.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app}, 0, &instance));
  VkPhysicalDevice all[8], card = 0;
  unsigned cards = 8;
  vkEnumeratePhysicalDevices(instance, &cards, all);
  VkPhysicalDeviceProperties what;
  for (unsigned i = 0; i < cards && !card; i++) {
    vkGetPhysicalDeviceProperties(all[i], &what);
    if (what.vendorID == 0x10de) card = all[i];
  }
  if (!card) { printf("no card of NVIDIA\n"); return 1; }
  printf("%s, driver %u.%u.%u\n", what.deviceName, what.driverVersion >> 22, what.driverVersion >> 14 & 255, what.driverVersion >> 6 & 255);

  float priority = 1;
  VkDeviceQueueCreateInfo queues = {.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueCount = 1, .pQueuePriorities = &priority};
  VkDevice device;
  OK(vkCreateDevice(card, &(VkDeviceCreateInfo){.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queues}, 0, &device));
  VkQueue queue;
  vkGetDeviceQueue(device, 0, 0, &queue);

  VkBuffer buffer;
  OK(vkCreateBuffer(device, &(VkBufferCreateInfo){.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = 4 * ROWS, .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT}, 0, &buffer));
  VkMemoryRequirements needs;
  vkGetBufferMemoryRequirements(device, buffer, &needs);
  VkPhysicalDeviceMemoryProperties kinds;
  vkGetPhysicalDeviceMemoryProperties(card, &kinds);
  unsigned kind = 0, wanted = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  while (!(needs.memoryTypeBits >> kind & 1) || (kinds.memoryTypes[kind].propertyFlags & wanted) != wanted) kind++;
  VkDeviceMemory memory;
  OK(vkAllocateMemory(device, &(VkMemoryAllocateInfo){.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = needs.size, .memoryTypeIndex = kind}, 0, &memory));
  OK(vkBindBufferMemory(device, buffer, memory, 0));
  unsigned *numbers;
  OK(vkMapMemory(device, memory, 0, VK_WHOLE_SIZE, 0, (void **)&numbers));
  for (unsigned i = 0; i < ROWS; i++) numbers[i] = (i + 1) * 2654435761u;

  VkDescriptorSetLayoutBinding binding = {.descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .descriptorCount = 1, .stageFlags = VK_SHADER_STAGE_COMPUTE_BIT};
  VkDescriptorSetLayout sets;
  OK(vkCreateDescriptorSetLayout(device, &(VkDescriptorSetLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 1, .pBindings = &binding}, 0, &sets));
  VkPipelineLayout layout;
  OK(vkCreatePipelineLayout(device, &(VkPipelineLayoutCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &sets}, 0, &layout));
  VkShaderModule shader;
  OK(vkCreateShaderModule(device, &(VkShaderModuleCreateInfo){.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = size, .pCode = code}, 0, &shader));
  signal(SIGILL, crashed);
  VkComputePipelineCreateInfo info = {.sType = VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = layout};
  info.stage = (VkPipelineShaderStageCreateInfo){.sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT, .module = shader, .pName = "main"};
  if (getenv("NO_OPT")) info.flags = VK_PIPELINE_CREATE_DISABLE_OPTIMIZATION_BIT;
  VkPipeline pipeline;
  OK(vkCreateComputePipelines(device, 0, 1, &info, 0, &pipeline));

  VkDescriptorPoolSize room = {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1};
  VkDescriptorPool pool;
  OK(vkCreateDescriptorPool(device, &(VkDescriptorPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 1, .pPoolSizes = &room}, 0, &pool));
  VkDescriptorSet set;
  OK(vkAllocateDescriptorSets(device, &(VkDescriptorSetAllocateInfo){.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = pool, .descriptorSetCount = 1, .pSetLayouts = &sets}, &set));
  VkDescriptorBufferInfo whole = {buffer, 0, VK_WHOLE_SIZE};
  vkUpdateDescriptorSets(device, 1, &(VkWriteDescriptorSet){.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &whole}, 0, 0);

  VkCommandPool commands;
  OK(vkCreateCommandPool(device, &(VkCommandPoolCreateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO}, 0, &commands));
  VkCommandBuffer command;
  OK(vkAllocateCommandBuffers(device, &(VkCommandBufferAllocateInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = commands, .commandBufferCount = 1}, &command));
  OK(vkBeginCommandBuffer(command, &(VkCommandBufferBeginInfo){.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO}));
  vkCmdBindPipeline(command, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
  vkCmdBindDescriptorSets(command, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, 0);
  vkCmdDispatch(command, ROWS, 1, 1);
  OK(vkEndCommandBuffer(command));
  OK(vkQueueSubmit(queue, 1, &(VkSubmitInfo){.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &command}, 0));
  OK(vkQueueWaitIdle(queue));

  unsigned wrong = 0;
  for (unsigned i = 0; i < ROWS; i++) {
    unsigned b = (i + 1) * 2654435761u, right = expected(args[1], i, b);
    if (numbers[i] != right && wrong++ < 4) printf("row %u, number %08x: %08x, and %08x is right\n", i, b, numbers[i], right);
  }
  printf("%u of %u rows are wrong\n", wrong, ROWS);
  return 0;
}
```
