
undefined8 FUN_1800ffc20(longlong param_1,uint param_2)

{
  short sVar1;
  undefined2 uVar2;
  undefined4 uVar3;
  char cVar4;
  longlong *plVar5;
  longlong lVar6;
  longlong lVar7;
  undefined8 uVar8;
  longlong lVar9;
  int iVar10;
  undefined8 uVar11;
  undefined4 local_res8;
  int local_resc;
  undefined2 local_res18;
  undefined2 local_res1a;
  undefined4 local_res1c;
  undefined2 local_res20;
  undefined2 local_res22;
  undefined4 local_res24;
  undefined8 local_78;
  undefined4 local_68;
  undefined4 uStack_64;
  undefined8 local_58;
  
  lVar9 = (longlong)(int)param_2;
  uVar11 = 0;
  if ((param_2 < *(uint *)(param_1 + 0x2a0)) &&
     (sVar1 = *(short *)(*(longlong *)(param_1 + 0x290) + lVar9 * 2), -1 < sVar1)) {
    plVar5 = (longlong *)FUN_180044d40();
    lVar6 = (**(code **)(*plVar5 + 0x78))(plVar5,(int)sVar1);
    local_resc = (int)*(short *)(lVar6 + 0x2a);
    local_res8 = (int)*(short *)(lVar6 + 0x28);
    plVar5 = (longlong *)FUN_1803638b0();
    local_78 = CONCAT44(local_resc,local_res8);
    (**(code **)(*plVar5 + 0xa8))(plVar5,param_2,&local_78,*(undefined8 *)(param_1 + 0x1e8),0);
    cVar4 = FUN_180044fb0();
    if (cVar4 == '\0') {
      local_78 = 0xe074eef4;
      FUN_1805fab20(0xe074eef4,&local_res8,param_2);
    }
    lVar7 = FUN_180042d00(lVar6);
    if ((int)*(short *)(lVar7 + 0x1e) == param_2) {
      uVar3 = *(undefined4 *)(*(longlong *)(param_1 + 0x1e8) + 0xd8);
      uVar8 = FUN_180044d40();
      uVar8 = FUN_180052c30(uVar8);
      FUN_18025d460(uVar8,lVar6,0xffffffff,uVar3);
    }
  }
  if (param_2 < *(uint *)(param_1 + 0x2a0)) {
    *(undefined2 *)(*(longlong *)(param_1 + 0x290) + lVar9 * 2) = 0xffff;
  }
  lVar6 = *(longlong *)(param_1 + 0x1d0);
  iVar10 = 0;
  if (lVar6 != (ulonglong)*(uint *)(param_1 + 0x1e0) * 0x38 + lVar6) {
    do {
      if ((*(int *)(lVar6 + 0x30) == 1) && (*(uint *)(lVar6 + 0x14) == param_2)) {
        uVar11 = 1;
        if (iVar10 == 0) {
          FUN_180101370();
          FUN_180101400(param_1);
          if (*(int *)(param_1 + 0x1e0) != 0) {
            *(undefined1 *)(param_1 + 0x3ac) = 1;
          }
        }
        else {
          FUN_180103540(param_1,iVar10);
        }
        lVar6 = *(longlong *)(param_1 + 0x1e8);
        if (*(char *)(lVar6 + 0x208) == '\0') {
          local_resc = *(int *)(lVar6 + 0xa8);
          local_78 = 0x2842ce14;
          local_res8 = CONCAT22(2,*(undefined2 *)(lVar6 + 0xd8));
          FUN_1805fb9d0(0x2842ce14,&local_res8,1,0xffffffff);
          uVar3 = *(undefined4 *)(*(longlong *)(param_1 + 0x1e8) + 0xa8);
          uVar2 = *(undefined2 *)(*(longlong *)(param_1 + 0x1e8) + 0xd8);
          if (*(int *)(param_1 + 0x1e0) == 0) {
            local_68 = 0x92492f56;
            uStack_64 = 0;
            local_res1a = 2;
            local_res18 = uVar2;
            local_res1c = uVar3;
            FUN_1805fb890(0x92492f56,&local_res18,0x6f471c0c);
            lVar6 = *(longlong *)(param_1 + 0x1d0);
            iVar10 = 0;
            goto LAB_1800ffe80;
          }
          local_58 = 0x92492f56;
          local_res22 = 2;
          local_res20 = uVar2;
          local_res24 = uVar3;
          FUN_1805fb9d0(0x92492f56,&local_res20,0x2b00ae42,iVar10);
        }
        lVar6 = *(longlong *)(param_1 + 0x1d0);
        iVar10 = 0;
      }
      else {
        iVar10 = iVar10 + 1;
        lVar6 = lVar6 + 0x38;
      }
LAB_1800ffe80:
    } while (lVar6 != (ulonglong)*(uint *)(param_1 + 0x1e0) * 0x38 + *(longlong *)(param_1 + 0x1d0))
    ;
  }
  if (param_2 < *(uint *)(param_1 + 0x228)) {
    *(undefined4 *)(*(longlong *)(param_1 + 0x218) + lVar9 * 4) = 0;
  }
  lVar9 = *(longlong *)(param_1 + 0x1e8);
  if ((*(char *)(lVar9 + 0x208) == '\0') &&
     ((*(int *)(param_1 + 0x1e0) == 0 || (*(longlong *)(param_1 + 0x1d0) == 0)))) {
    local_resc = *(undefined4 *)(lVar9 + 0xa8);
    local_res8 = CONCAT22(2,*(undefined2 *)(lVar9 + 0xd8));
    local_58 = 0x40fb81ed;
    FUN_1805fcec0(&local_res18,*(undefined4 *)(lVar9 + 0xd8),0x40fb81ed,&local_res8);
  }
  return uVar11;
}


