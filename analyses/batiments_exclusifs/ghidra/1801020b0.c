
undefined8 FUN_1801020b0(longlong param_1,longlong param_2,int *param_3)

{
  int *piVar1;
  short sVar2;
  short sVar3;
  uint uVar4;
  undefined4 uVar5;
  char cVar6;
  undefined1 uVar7;
  char cVar8;
  undefined2 uVar9;
  longlong *plVar10;
  longlong lVar11;
  undefined8 uVar12;
  undefined8 uVar13;
  longlong lVar14;
  longlong lVar15;
  undefined8 *puVar16;
  int iVar17;
  undefined1 uVar18;
  int iVar19;
  uint uVar20;
  uint uVar21;
  longlong lVar22;
  undefined8 local_res10;
  char local_res20;
  undefined1 uStackX_21;
  undefined2 uStackX_22;
  uint uStackX_24;
  uint in_stack_ffffffffffffff78;
  int local_58;
  int local_54;
  undefined8 local_50;
  
  uVar4 = *(uint *)(param_2 + 0x14);
  lVar22 = (longlong)(int)uVar4;
  if ((*(byte *)(param_2 + 0x159) & 0x10) == 0) {
    plVar10 = (longlong *)FUN_1807d04a0();
    if ((ulonglong)uVar4 < (ulonglong)(plVar10[1] - *plVar10 >> 3)) {
      lVar11 = *(longlong *)(*plVar10 + (ulonglong)uVar4 * 8);
    }
    else {
      lVar11 = 0;
    }
    lVar14 = *(longlong *)(lVar11 + 0x218);
    lVar15 = FUN_180044d40();
    local_res10 = lVar15;
    if (lVar14 == 0) {
      uVar12 = FUN_180043d80(*(undefined8 *)(param_1 + 0x1e8));
      iVar19 = FUN_18005f2d0(uVar12);
      local_res10 = lVar15;
    }
    else {
      uVar5 = *(undefined4 *)(lVar14 + 0x14);
      lVar14 = *(longlong *)(param_1 + 0x1e8) + 0xb58;
      cVar6 = FUN_18011f000(lVar14,uVar5);
      if (cVar6 == '\0') {
        return 0;
      }
      if ((*param_3 < -0x270e) || (param_3[1] < -0x270e)) {
        iVar19 = FUN_18011ed40(lVar14,uVar5);
      }
      else {
        cVar6 = FUN_18011f020(lVar14,uVar5,param_3);
        if (cVar6 == '\0') {
          return 0;
        }
        iVar19 = *(int *)(local_res10 + 0x28) * param_3[1] + *param_3;
      }
    }
    if (iVar19 < 0) {
      return 0;
    }
    piVar1 = (int *)(local_res10 + 0x28);
    local_res10._4_4_ = iVar19 / *piVar1;
    local_res10._0_4_ = iVar19 % *piVar1;
    for (plVar10 = *(longlong **)(lVar11 + 0x1e0); uVar20 = 0xffffffff,
        plVar10 != *(longlong **)(lVar11 + 0x1e8); plVar10 = plVar10 + 1) {
      if (*plVar10 != 0) {
        uVar20 = *(uint *)(*(longlong *)(*plVar10 + 0x30) + 0x14);
        if (uVar20 < *(uint *)(param_1 + 0x2a0)) {
          iVar17 = (int)*(short *)(*(longlong *)(param_1 + 0x290) + (longlong)(int)uVar20 * 2);
        }
        else {
          iVar17 = -1;
        }
        if (iVar17 == iVar19) break;
      }
    }
    uVar21 = uVar20;
    if ((*(byte *)(lVar11 + 0x158) & 0x10) != 0) {
      puVar16 = (undefined8 *)FUN_1807d04a0();
      for (plVar10 = (longlong *)*puVar16; uVar21 = uVar20, plVar10 != (longlong *)puVar16[1];
          plVar10 = plVar10 + 1) {
        lVar11 = *plVar10;
        if ((lVar11 != 0) && ((*(byte *)(lVar11 + 0x158) & 0x10) != 0)) {
          uVar21 = *(uint *)(lVar11 + 0x14);
          if (uVar21 != uVar4) {
            if (uVar21 < *(uint *)(param_1 + 0x2a0)) {
              iVar17 = (int)*(short *)(*(longlong *)(param_1 + 0x290) + (longlong)(int)uVar21 * 2);
            }
            else {
              iVar17 = -1;
            }
            if (iVar17 == iVar19) break;
          }
        }
      }
    }
    uVar7 = 2;
    if (uVar21 == 0xffffffff) {
      if ((uVar4 < *(uint *)(param_1 + 0x2a0)) &&
         (*(short *)(*(longlong *)(param_1 + 0x290) + lVar22 * 2) != -1)) goto LAB_18010276d;
      cVar6 = FUN_18010c450(*(longlong *)(param_1 + 0x1e8) + 0xcb0,uVar4);
      if (uVar4 < *(uint *)(param_1 + 0x2a0)) {
        *(short *)(*(longlong *)(param_1 + 0x290) + lVar22 * 2) = (short)iVar19;
      }
      plVar10 = (longlong *)FUN_1803638b0();
      local_50 = CONCAT44(local_res10._4_4_,(int)local_res10);
      (**(code **)(*plVar10 + 0x90))
                (plVar10,uVar4,&local_50,*(undefined8 *)(param_1 + 0x1e8),0,cVar6 == '\0');
      if (cVar6 != '\0') {
        local_50 = 0xccb6d5bee66012a7;
        uStackX_24 = *(undefined4 *)(*(longlong *)(param_1 + 0x1e8) + 0xa8);
        uVar9 = *(undefined2 *)(*(longlong *)(param_1 + 0x1e8) + 0xd8);
        local_res20 = (char)uVar9;
        uStackX_21 = (undefined1)((ushort)uVar9 >> 8);
        uStackX_22 = 2;
        FUN_1805fb580(0xccb6d5bee66012a7,&local_res20,&local_res10,uVar4,0);
        goto LAB_18010276d;
      }
    }
    else {
      FUN_1800ffc20(param_1,uVar21);
      if (uVar4 < *(uint *)(param_1 + 0x2a0)) {
        *(short *)(*(longlong *)(param_1 + 0x290) + lVar22 * 2) = (short)iVar19;
      }
      plVar10 = (longlong *)FUN_1803638b0();
      local_50 = CONCAT44(local_res10._4_4_,(int)local_res10);
      (**(code **)(*plVar10 + 0x90))(plVar10,uVar4,&local_50,*(undefined8 *)(param_1 + 0x1e8),0,1);
    }
    local_50 = 0x7c83dae;
    FUN_1805fac20(0x7c83dae,&local_res10,uVar4,0);
LAB_18010276d:
    lVar22 = FUN_180044d70();
    if (*(char *)(lVar22 + 0x2b) == '\0') {
      lVar22 = FUN_180044e80();
      uVar20 = *(int *)(lVar22 + 200) * local_res10._4_4_ + (int)local_res10;
      if (((uVar20 < *(uint *)(*(longlong *)(lVar22 + 0x120) + 8)) &&
          (0 < *(short *)(*(longlong *)(*(longlong *)(lVar22 + 0x120) + 0x10) +
                         (ulonglong)uVar20 * 2))) ||
         (uVar7 = 1, *(char *)((ulonglong)uVar20 + *(longlong *)(lVar22 + 0x138)) != '\0')) {
        local_res20 = -0x12;
        uStackX_21 = 0x1b;
        uStackX_22 = 0x37a;
        uStackX_24 = uVar4;
        FUN_1805fab20(CONCAT44(uVar4,0x37a1bee),&local_res10,uVar7);
      }
    }
    return 1;
  }
  plVar10 = (longlong *)FUN_180044d40();
  if ((*param_3 < -0x270e) || (param_3[1] < -0x270e)) {
    uVar12 = *(undefined8 *)(param_1 + 0x1e8);
    lVar11 = FUN_1803638b0();
    lVar11 = FUN_18064d630(lVar11 + 8,uVar12,uVar4);
  }
  else {
    lVar11 = (**(code **)(*plVar10 + 0x50))(plVar10,param_3);
  }
  if (lVar11 == 0) {
    return 0;
  }
  if (((uVar4 < *(uint *)(param_1 + 0x228)) &&
      (0 < *(int *)(*(longlong *)(param_1 + 0x218) + lVar22 * 4))) ||
     ((uVar4 < *(uint *)(param_1 + 0x2a0) &&
      (*(short *)(*(longlong *)(param_1 + 0x290) + lVar22 * 2) != -1)))) goto LAB_180102539;
  uVar12 = FUN_180053010(plVar10);
  uVar13 = FUN_180052c30(plVar10);
  lVar14 = FUN_180044f00(*(undefined4 *)(*(longlong *)(param_1 + 0x1e8) + 0xd8));
  cVar6 = FUN_1805d8d50(uVar12,lVar11,*(undefined8 *)(param_1 + 0x1e8),0);
  local_res20 = cVar6;
  uVar7 = FUN_18035fb00(lVar11,*(undefined8 *)(param_1 + 0x1e8),0);
  if ((uint)(int)*(short *)(lVar11 + 0x3c) < *(uint *)(param_1 + 0x210)) {
    uVar18 = *(undefined1 *)
              ((ulonglong)(uint)(int)*(short *)(lVar11 + 0x3c) + *(longlong *)(param_1 + 0x200));
  }
  else {
    uVar18 = 0;
  }
  in_stack_ffffffffffffff78 = in_stack_ffffffffffffff78 & 0xffffff00;
  local_res10._0_1_ = uVar7;
  cVar6 = FUN_18025bad0(uVar13,lVar11,uVar4,*(undefined4 *)(lVar14 + 0xd8),in_stack_ffffffffffffff78
                        ,cVar6,uVar7,0,uVar18,*(undefined8 *)(param_1 + 0x1e8));
  in_stack_ffffffffffffff78 = in_stack_ffffffffffffff78 & 0xffffff00;
  uVar7 = FUN_18025bad0(uVar13,lVar11,uVar4,*(undefined4 *)(lVar14 + 0xd8),in_stack_ffffffffffffff78
                        ,0,(char)local_res10,0,uVar18,*(undefined8 *)(param_1 + 0x1e8));
  local_res10 = CONCAT71(local_res10._1_7_,uVar7);
  in_stack_ffffffffffffff78 = in_stack_ffffffffffffff78 & 0xffffff00;
  local_res20 = FUN_18025bad0(uVar13,lVar11,uVar4,*(undefined4 *)(lVar14 + 0xd8),
                              in_stack_ffffffffffffff78,local_res20,0,0,uVar18,
                              *(undefined8 *)(param_1 + 0x1e8));
  plVar10 = (longlong *)FUN_1803638b0();
  (**(code **)(*plVar10 + 0xb8))(plVar10,uVar4,lVar11,*(undefined8 *)(param_1 + 0x1e8));
  cVar8 = FUN_18025d460(uVar13,lVar11,uVar4,*(undefined4 *)(*(longlong *)(param_1 + 0x1e8) + 0xd8));
  if (cVar8 == '\0') {
    return 0;
  }
  uVar9 = FUN_18005f2d0(lVar11);
  if (uVar4 < *(uint *)(param_1 + 0x2a0)) {
    *(undefined2 *)(*(longlong *)(param_1 + 0x290) + lVar22 * 2) = uVar9;
  }
  local_58 = (int)*(short *)(lVar11 + 0x28);
  local_54 = (int)*(short *)(lVar11 + 0x2a);
  local_50 = 0x7c83dae;
  FUN_1805fac20(0x7c83dae,&local_58,uVar4,0);
  lVar22 = FUN_180044d70();
  if (*(char *)(lVar22 + 0x2b) == '\0') {
    sVar2 = *(short *)(lVar11 + 0x28);
    sVar3 = *(short *)(lVar11 + 0x2a);
    lVar22 = FUN_180044e80();
    uVar20 = *(int *)(lVar22 + 200) * (int)sVar3 + (int)sVar2;
    if ((uVar20 < *(uint *)(*(longlong *)(lVar22 + 0x120) + 8)) &&
       (0 < *(short *)(*(longlong *)(*(longlong *)(lVar22 + 0x120) + 0x10) + (ulonglong)uVar20 * 2))
       ) {
      uVar7 = 2;
    }
    else {
      uVar7 = *(char *)((ulonglong)uVar20 + *(longlong *)(lVar22 + 0x138)) != '\0';
      if (!(bool)uVar7) goto LAB_1801023c6;
    }
    local_58 = (int)*(short *)(lVar11 + 0x28);
    local_54 = (int)*(short *)(lVar11 + 0x2a);
    local_50 = CONCAT44(uVar4,0x37a1bee);
    FUN_1805fab20(local_50,&local_58,uVar7);
  }
LAB_1801023c6:
  if (cVar6 != '\0') {
    if ((char)local_res10 == '\0') {
      local_50 = 0x878cd252;
      local_res10 = CONCAT44((int)*(short *)(lVar11 + 0x2a),(int)*(short *)(lVar11 + 0x28));
      FUN_1805fab20(0x878cd252,&local_res10,0);
      uVar12 = FUN_180044d40();
      uVar12 = FUN_180053010(uVar12);
      plVar10 = (longlong *)FUN_180044d40();
      local_res10 = CONCAT44((int)*(short *)(lVar11 + 0x2a),(int)*(short *)(lVar11 + 0x28));
      uVar13 = (**(code **)(*plVar10 + 0x38))(plVar10,&local_res10);
      FUN_1805dbfd0(uVar12,uVar13,0xffffffff);
    }
    if (local_res20 == '\0') {
      uVar12 = FUN_180044d40();
      uVar12 = FUN_180052f90(uVar12);
      plVar10 = (longlong *)FUN_180044d40();
      local_res10 = CONCAT44((int)*(short *)(lVar11 + 0x2a),(int)*(short *)(lVar11 + 0x28));
      uVar13 = (**(code **)(*plVar10 + 0x38))(plVar10,&local_res10);
      FUN_1805d2b20(uVar12,uVar13,0xffffffff,0);
      sVar2 = *(short *)(lVar11 + 0x44);
      if (sVar2 != -1) {
        uVar12 = FUN_180044d40();
        uVar12 = FUN_180052c30(uVar12);
        cVar6 = FUN_18025acf0(uVar12,lVar11,(int)sVar2,
                              *(undefined4 *)(*(longlong *)(param_1 + 0x1e8) + 0xd8),
                              in_stack_ffffffffffffff78 & 0xffffff00);
        if (cVar6 == '\0') {
          plVar10 = (longlong *)FUN_180044d40();
          local_res10 = CONCAT44((int)*(short *)(lVar11 + 0x2a),(int)*(short *)(lVar11 + 0x28));
          uVar13 = (**(code **)(*plVar10 + 0x38))(plVar10,&local_res10);
          FUN_18025d430(uVar12,uVar13,0xffffffff,0xffffffff,0xffffffff,0);
        }
      }
    }
  }
  FUN_1800da700(*(longlong *)(DAT_180b8aa68 + 0x280) + 0x1710,*(undefined8 *)(param_1 + 0x1e8),uVar4
               );
LAB_180102539:
  uVar12 = FUN_18072a920(*(longlong *)(param_1 + 0x1e8) + 0xc18);
  FUN_180110650(uVar12);
  return 1;
}


